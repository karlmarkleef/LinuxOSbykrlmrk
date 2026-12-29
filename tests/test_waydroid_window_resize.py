"""Automated regression tests for Waydroid live window resize (zero session restart)."""

from __future__ import annotations

import importlib.util
from importlib.machinery import SourceFileLoader
import io
import json
import unittest
import unittest.mock
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DAEMON_PATH = (
    ROOT / "os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-resize-daemon"
)
BROKER_PATH = (
    ROOT / "os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd"
)
HYPRLAND_LUA_PATH = (
    ROOT / "os/arch-base/profiles/desktop/airootfs/etc/skel/.config/hypr/hyprland.lua"
)


def _load_script(name: str, path: Path):
    loader = SourceFileLoader(name, str(path))
    spec = importlib.util.spec_from_loader(name, loader)
    assert spec is not None
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


daemon_mod = _load_script("mark_waydroid_resize_daemon", DAEMON_PATH)
broker_mod = _load_script("mark_waydroid_brokerd_resize", BROKER_PATH)


def _dummy_broker_cfg() -> object:
    return broker_mod.BrokerConfig(
        socket_spec="@test-resize",
        waydroid_bin="/bin/true",
        lxc_info_bin="/bin/true",
        cgroup_dir=Path("/nonexistent"),
        dev_dir=Path("/nonexistent"),
        mountinfo_path=Path("/nonexistent"),
        allow_uids=frozenset({0}),
    )


class WaydroidWindowResizeRegressionTests(unittest.TestCase):
    def test_rapid_resize_coalescing_minimized_guard_and_even_alignment(self) -> None:
        coalescer = daemon_mod.ResizeCoalescer(debounce_ms=150)

        # Rapid drag-resize burst (30 events in 30ms, odd dimensions)
        for i in range(30):
            coalescer.submit(801 + i * 9, 601 + i * 7, minimized=False, now=1.0 + i * 0.001)
            self.assertIsNone(coalescer.pop_ready(now=1.0 + i * 0.001))

        # After 150ms debounce, exactly ONE even-aligned 4-tuple update fires
        target = coalescer.pop_ready(now=1.30)
        self.assertIsNotNone(target)
        left, top, w, h = target
        self.assertEqual((left, top), (0, 0))
        self.assertEqual(w % 2, 0)
        self.assertEqual(h % 2, 0)

        # Duplicate identical resize is deduplicated
        coalescer.submit(w, h, left=left, top=top, minimized=False, now=2.0)
        self.assertIsNone(coalescer.pop_ready(now=2.5))

        # Minimized / 0x0 event is ignored (never sent to Android SurfaceFlinger)
        coalescer.submit(0, 0, minimized=True, now=3.0)
        self.assertIsNone(coalescer.pop_ready(now=3.5))

        # Fullscreen -> windowed transition
        coalescer.submit(1920, 1080, minimized=False, now=4.0)
        self.assertEqual(coalescer.pop_ready(now=4.2), (0, 0, 1920, 1080))
        coalescer.submit(1280, 720, minimized=False, now=5.0)
        self.assertEqual(coalescer.pop_ready(now=5.2), (0, 0, 1280, 720))

    def test_same_size_move_snap_tracking_and_monitor_relative_origin(self) -> None:
        coalescer = daemon_mod.ResizeCoalescer(debounce_ms=150)

        # Snap to left half of 1920x1080 display
        coalescer.submit(960, 1080, left=0, top=0, now=1.0)
        self.assertEqual(coalescer.pop_ready(now=1.2), (0, 0, 960, 1080))

        # Move/snap SAME SIZE (960x1080) to right half (left=960) -> MUST NOT be dropped!
        coalescer.submit(960, 1080, left=960, top=0, now=2.0)
        self.assertEqual(coalescer.pop_ready(now=2.2), (960, 0, 960, 1080))

        # Identical position+size is deduplicated
        coalescer.submit(960, 1080, left=960, top=0, now=3.0)
        self.assertIsNone(coalescer.pop_ready(now=3.2))

        # Monitor-relative coordinates clamped >= 0
        monitors = {0: (0, 0), 1: (1920, 0)}
        self.assertEqual(
            daemon_mod.compute_monitor_relative_origin([1960, 40], 1, monitors),
            (40, 40),
        )
        self.assertEqual(
            daemon_mod.compute_monitor_relative_origin([1900, -15], 1, monitors),
            (0, 0),
        )

        # query_hyprland_waydroid_windows() keys by normalized address & applies monitor origin
        fake_clients = json.dumps(
            [
                {
                    "address": "0x55A1B2C3",
                    "class": "waydroid.org.fdroid.fdroid",
                    "at": [2000, 60],
                    "size": [800, 600],
                    "monitor": 1,
                    "mapped": True,
                    "hidden": False,
                },
                {
                    "address": "0x99999999",
                    "class": "kitty",
                    "at": [0, 0],
                    "size": [800, 600],
                    "monitor": 0,
                    "mapped": True,
                    "hidden": False,
                },
            ]
        )
        fake_monitors = json.dumps(
            [
                {"id": 0, "x": 0, "y": 0, "width": 1920, "height": 1080},
                {"id": 1, "x": 1920, "y": 0, "width": 1920, "height": 1080},
            ]
        )

        def fake_run(argv, **_kwargs):
            cp = unittest.mock.Mock()
            cp.returncode = 0
            if argv == ["hyprctl", "clients", "-j"]:
                cp.stdout = fake_clients
            elif argv == ["hyprctl", "monitors", "-j"]:
                cp.stdout = fake_monitors
            else:
                cp.returncode = 1
                cp.stdout = ""
            return cp

        with unittest.mock.patch.object(daemon_mod.subprocess, "run", side_effect=fake_run):
            wins = daemon_mod.query_hyprland_waydroid_windows()
        self.assertEqual(len(wins), 1)
        self.assertEqual(wins[0]["address"], "55a1b2c3")
        self.assertEqual(wins[0]["window_key"], "55a1b2c3")
        self.assertEqual(wins[0]["left"], 80)
        self.assertEqual(wins[0]["top"], 60)
        self.assertEqual(wins[0]["package"], "org.fdroid.fdroid")

    def test_coalescer_retry_on_broker_failure_and_openwindow_race(self) -> None:
        # 1. Direct ResizeCoalescer peek_ready / mark_applied split
        c = daemon_mod.ResizeCoalescer(debounce_ms=150)
        c.submit(800, 600, left=10, top=20, now=1.0)
        ready1 = c.peek_ready(now=1.2)
        self.assertEqual(ready1, (10, 20, 800, 600))
        self.assertIsNone(c.last_applied)
        # Without mark_applied, target remains ready for retry
        self.assertEqual(c.peek_ready(now=1.3), (10, 20, 800, 600))
        # defer_retry debounces next retry attempt without dropping pending
        c.defer_retry(now=1.3)
        self.assertIsNone(c.peek_ready(now=1.4))
        self.assertEqual(c.peek_ready(now=1.5), (10, 20, 800, 600))
        # Repeating submit with identical pending geometry does not starve debounce
        c.submit(800, 600, left=10, top=20, now=1.45)
        self.assertEqual(c.peek_ready(now=1.5), (10, 20, 800, 600))
        # Only mark_applied commits last_applied
        c.mark_applied(ready1)
        self.assertEqual(c.last_applied, (10, 20, 800, 600))
        self.assertIsNone(c.peek_ready(now=2.0))

        # 2. Multi-window openwindow>> race + transient task_resize failure retries automatically
        mwc = daemon_mod.MultiWindowResizeCoalescer(debounce_ms=150)
        mwc.submit_window(
            "waydroid.org.fdroid.fdroid",
            800,
            600,
            left=100,
            top=50,
            package="org.fdroid.fdroid",
            address="0xabc123",
            now=1.0,
        )

        # Attempt 1: task_list returns empty (openwindow>> race before Android creates Task)
        with unittest.mock.patch.object(
            daemon_mod,
            "send_broker_request",
            return_value={"ok": True, "tasks": []},
        ):
            res1 = daemon_mod.apply_ready_updates(mwc, broker_socket="@test", now=1.2)
        self.assertEqual(len(res1), 1)
        self.assertFalse(res1[0]["ok"])
        # Retry is debounced at 1.25, then ready again at 1.40
        self.assertEqual(mwc.peek_ready_all(now=1.25), [])
        self.assertEqual(len(mwc.peek_ready_all(now=1.40)), 1)

        # Attempt 2: task appears, but task_resize returns transient error -> still NOT committed
        with unittest.mock.patch.object(
            daemon_mod,
            "send_broker_request",
            side_effect=[
                {"ok": True, "tasks": [{"task_id": 42, "package": "org.fdroid.fdroid"}]},
                {"ok": False, "error": "transient error"},
            ],
        ):
            res2 = daemon_mod.apply_ready_updates(mwc, broker_socket="@test", now=1.40)
        self.assertFalse(res2[0]["ok"])
        self.assertEqual(len(mwc.peek_ready_all(now=1.60)), 1)

        # Attempt 3: task_resize succeeds -> last_applied committed, no more retries
        with unittest.mock.patch.object(
            daemon_mod,
            "send_broker_request",
            side_effect=[
                {"ok": True, "tasks": [{"task_id": 42, "package": "org.fdroid.fdroid"}]},
                {"ok": True, "task_id": 42},
            ],
        ) as mock_req:
            res3 = daemon_mod.apply_ready_updates(mwc, broker_socket="@test", now=1.60)
        self.assertTrue(res3[0]["ok"])
        self.assertEqual(mwc.peek_ready_all(now=2.00), [])
        # Confirm exact task_resize bounds passed to broker
        resize_call = mock_req.call_args_list[1].args[0]
        self.assertEqual(
            resize_call,
            {
                "op": "task_resize",
                "task_id": 42,
                "left": 100,
                "top": 50,
                "right": 900,
                "bottom": 650,
            },
        )

    def test_multi_window_address_keying_and_closewindow_eviction(self) -> None:
        mwc = daemon_mod.MultiWindowResizeCoalescer(debounce_ms=150)

        k1 = mwc.submit_window(
            "waydroid.org.fdroid.fdroid",
            800,
            600,
            left=0,
            top=0,
            package="org.fdroid.fdroid",
            address="0x55AA11",
            now=1.0,
        )
        k2 = mwc.submit_window(
            "waydroid.org.mozilla.firefox",
            1024,
            768,
            left=800,
            top=0,
            package="org.mozilla.firefox",
            address="0x55AA22",
            now=1.0,
        )
        self.assertEqual(k1, "55aa11")
        self.assertEqual(k2, "55aa22")
        self.assertTrue(mwc.has_tracked_windows())
        self.assertEqual(len(mwc.pop_ready_all(now=1.2)), 2)

        # Hyprland closewindow>> emits bare hex address without 0x prefix
        self.assertTrue(mwc.remove_window("55aa11"))
        self.assertFalse(mwc.remove_window("55aa11"))
        self.assertEqual(mwc.tracked_keys(), ["55aa22"])

        # Relaunching window with same geometry (even same address) is NOT suppressed by stale state
        mwc.submit_window(
            "waydroid.org.fdroid.fdroid",
            800,
            600,
            left=0,
            top=0,
            package="org.fdroid.fdroid",
            address="0x55AA11",
            now=2.0,
        )
        ready_relaunch = mwc.pop_ready_all(now=2.2)
        self.assertEqual(len(ready_relaunch), 1)
        self.assertEqual(ready_relaunch[0]["window_key"], "55aa11")

        # Evict both -> has_tracked_windows() becomes False (stops idle polling)
        mwc.remove_window("0x55AA11")
        mwc.remove_window("55aa22")
        self.assertFalse(mwc.has_tracked_windows())

    def test_dumpsys_multiline_a13_task_parsing_and_legacy_fallback(self) -> None:
        dumpsys_sample = "\n".join(
            [
                "ACTIVITY MANAGER ACTIVITIES (dumpsys activity activities)",
                "Display #0 (activities from top to bottom):",
                "  * Task{root001 #1 type=home mode=fullscreen}",
                "    mBounds=Rect(0, 0 - 1920, 1080)",
                "    isVisible=true",
                "  * Task{a1b2c3d #101 type=standard A=10123:org.fdroid.fdroid U=0 mode=freeform sz=1}",
                "    mLastNonFullscreenBounds=Rect(1, 2 - 3, 4)",
                "    mBounds=Rect(-20, -10 - 780, 590)",
                "    realActivity=org.fdroid.fdroid/.RealLaunchActivity",
                "    topActivity=ComponentInfo{org.fdroid.fdroid/.views.main.MainActivity}",
                "    isVisible=true",
                "  * Task{e4f5a6b #102 type=standard A=10124:org.mozilla.firefox U=0 visible=true}",
                "    bounds=Rect(800, 0 - 1824, 768)",
                "    realActivity=org.mozilla.firefox/org.mozilla.firefox.App",
                "  * Task{c7d8e9f #103 type=standard A=10125:com.example.onlypkg U=0 visible=false}",
                "Recent tasks:",
                "  * Recent #0: Task{c7d8e9f #103 type=standard A=10125:com.example.onlypkg U=0}",
                "    mBounds=Rect(40, 50 - 840, 650)",
                "taskId=104: com.legacy.app/.LegacyAct visible=true bounds=Rect(-5, 10 - 635, 490)",
            ]
        )

        tasks = broker_mod.parse_dumpsys_activity_tasks(dumpsys_sample)
        by_id = {t["task_id"]: t for t in tasks}
        self.assertEqual(sorted(by_id.keys()), [101, 102, 103, 104])

        # Task 101: indented negative mBounds (not mLastNonFullscreenBounds), topActivity wins over realActivity
        self.assertEqual(by_id[101]["package"], "org.fdroid.fdroid")
        self.assertEqual(by_id[101]["activity"], ".views.main.MainActivity")
        self.assertEqual(
            by_id[101]["bounds"], {"left": -20, "top": -10, "right": 780, "bottom": 590}
        )
        self.assertTrue(by_id[101]["visible"])

        # Task 102: indented bounds=Rect(...), realActivity fallback, visible=true on header
        self.assertEqual(by_id[102]["package"], "org.mozilla.firefox")
        self.assertEqual(by_id[102]["activity"], "org.mozilla.firefox.App")
        self.assertEqual(
            by_id[102]["bounds"], {"left": 800, "top": 0, "right": 1824, "bottom": 768}
        )
        self.assertTrue(by_id[102]["visible"])

        # Task 103: enriched from Recent tasks block without duplicating task_id
        self.assertEqual(by_id[103]["package"], "com.example.onlypkg")
        self.assertIsNone(by_id[103]["activity"])
        self.assertEqual(
            by_id[103]["bounds"], {"left": 40, "top": 50, "right": 840, "bottom": 650}
        )
        self.assertFalse(by_id[103]["visible"])

        # Task 104: legacy single-line fallback with negative left
        self.assertEqual(by_id[104]["package"], "com.legacy.app")
        self.assertEqual(by_id[104]["activity"], ".LegacyAct")
        self.assertEqual(
            by_id[104]["bounds"], {"left": -5, "top": 10, "right": 635, "bottom": 490}
        )
        self.assertTrue(by_id[104]["visible"])

        # Verify task_list broker op integrates parse_dumpsys_activity_tasks
        cfg = _dummy_broker_cfg()
        with unittest.mock.patch.object(
            broker_mod,
            "_run_native_container_cmd",
            return_value=(0, dumpsys_sample, "", None),
        ):
            resp = broker_mod.dispatch_request({"op": "task_list"}, cfg)
        self.assertTrue(resp["ok"])
        self.assertEqual(len(resp["tasks"]), 4)

    def test_broker_task_focus_a13_reorder_monkey_and_stale_task_not_found(self) -> None:
        dumpsys_sample = "\n".join(
            [
                "  * Task{a1b2c3d #101 type=standard A=10123:org.fdroid.fdroid U=0}",
                "    mBounds=Rect(0, 0 - 800, 600)",
                "    topActivity=ComponentInfo{org.fdroid.fdroid/.views.main.MainActivity}",
                "    isVisible=true",
                "  * Task{c7d8e9f #103 type=standard A=10125:com.example.onlypkg U=0}",
                "    mBounds=Rect(40, 50 - 840, 650)",
            ]
        )
        cfg = _dummy_broker_cfg()

        # 1. Stale/missing task_id -> ERR_TASK_NOT_FOUND cleanly (never invokes am task focus)
        calls_stale: list[list[str]] = []

        def fake_run_stale(_cfg, cmd, **_kwargs):
            calls_stale.append(list(cmd))
            return (0, dumpsys_sample, "", None)

        with unittest.mock.patch.object(
            broker_mod, "_run_native_container_cmd", side_effect=fake_run_stale
        ):
            res_stale = broker_mod.dispatch_request({"op": "task_focus", "task_id": 999}, cfg)
        self.assertFalse(res_stale["ok"])
        self.assertEqual(res_stale["error_code"], "ERR_TASK_NOT_FOUND")
        self.assertIn("999", res_stale["error"])
        self.assertEqual(calls_stale, [["/system/bin/dumpsys", "activity", "activities"]])

        # 2. Task with package + activity -> am start --user 0 --activity-reorder-to-front -n pkg/act
        calls_act: list[list[str]] = []

        def fake_run_act(_cfg, cmd, **_kwargs):
            calls_act.append(list(cmd))
            if cmd[0] == "/system/bin/dumpsys":
                return (0, dumpsys_sample, "", None)
            return (0, "Starting: Intent { cmp=org.fdroid.fdroid/.views.main.MainActivity }\n", "", None)

        with unittest.mock.patch.object(
            broker_mod, "_run_native_container_cmd", side_effect=fake_run_act
        ):
            res_act = broker_mod.dispatch_request({"op": "task_focus", "task_id": 101}, cfg)
        self.assertTrue(res_act["ok"], res_act)
        self.assertEqual(res_act["task_id"], 101)
        self.assertEqual(res_act["package"], "org.fdroid.fdroid")
        self.assertEqual(res_act["activity"], ".views.main.MainActivity")
        self.assertEqual(
            calls_act[1],
            [
                "/system/bin/am",
                "start",
                "--user",
                "0",
                "--activity-reorder-to-front",
                "-n",
                "org.fdroid.fdroid/.views.main.MainActivity",
            ],
        )

        # 3. Task with only package -> monkey fallback via _run_native_container_cmd
        calls_pkg: list[list[str]] = []

        def fake_run_pkg(_cfg, cmd, **_kwargs):
            calls_pkg.append(list(cmd))
            if cmd[0] == "/system/bin/dumpsys":
                return (0, dumpsys_sample, "", None)
            return (0, "Events injected: 1\n", "", None)

        with unittest.mock.patch.object(
            broker_mod, "_run_native_container_cmd", side_effect=fake_run_pkg
        ):
            res_pkg = broker_mod.dispatch_request({"op": "task_focus", "task_id": 103}, cfg)
        self.assertTrue(res_pkg["ok"], res_pkg)
        self.assertEqual(
            calls_pkg[1],
            [
                "/system/bin/monkey",
                "-p",
                "com.example.onlypkg",
                "-c",
                "android.intent.category.LAUNCHER",
                "1",
            ],
        )

        # Static regression guard: broker must never invoke nonexistent AOSP 13 `am task focus`
        broker_src = BROKER_PATH.read_text(encoding="utf-8")
        self.assertNotIn('"task", "focus"', broker_src)

    def test_broker_multi_window_status_enable_and_am_start_monkey_native_path(self) -> None:
        cfg = _dummy_broker_cfg()

        # 1. multi_window_status queries enable_non_resizable_multi_window and propagates run_err
        with unittest.mock.patch.object(
            broker_mod,
            "_run_native_container_cmd",
            side_effect=[
                (0, "true\n", "", None),
                (0, "1\n", "", None),
                (0, "1\n", "", None),
                (0, "1\n", "", None),
            ],
        ) as mock_mw:
            st = broker_mod.dispatch_request({"op": "multi_window_status"}, cfg)
        self.assertTrue(st["ok"])
        self.assertTrue(st["multi_windows"])
        self.assertTrue(st["freeform_support"])
        self.assertTrue(st["force_resizable_activities"])
        self.assertTrue(st["non_resizable_multi_window"])
        queried_cmds = [c.args[1] for c in mock_mw.call_args_list]
        self.assertIn(
            ["/system/bin/settings", "get", "global", "enable_non_resizable_multi_window"],
            queried_cmds,
        )

        with unittest.mock.patch.object(
            broker_mod,
            "_run_native_container_cmd",
            side_effect=[
                (0, "true\n", "", None),
                (1, "", "", "Waydroid container is not running"),
            ],
        ):
            st_err = broker_mod.dispatch_request({"op": "multi_window_status"}, cfg)
        self.assertFalse(st_err["ok"])
        self.assertEqual(st_err["error_code"], "ERR_RUNTIME_UNAVAILABLE")

        # 2. multi_window_enable also reads/reports persist.waydroid.multi_windows
        with unittest.mock.patch.object(
            broker_mod,
            "_run_native_container_cmd",
            side_effect=[
                (0, "", "", None),
                (0, "", "", None),
                (0, "", "", None),
                (0, "true\n", "", None),
            ],
        ) as mock_en:
            en = broker_mod.dispatch_request({"op": "multi_window_enable"}, cfg)
        self.assertTrue(en["ok"])
        self.assertTrue(en["multi_windows"])
        self.assertTrue(en["non_resizable_multi_window"])
        self.assertEqual(
            mock_en.call_args_list[-1].args[1],
            ["/system/bin/getprop", "persist.waydroid.multi_windows"],
        )

        # 3. am_start without activity uses _run_native_container_cmd (auto-unfreeze + lxc-attach)
        with unittest.mock.patch.object(
            broker_mod,
            "_run_native_container_cmd",
            side_effect=[
                (0, "Events injected: 1\n", "", None),
                (0, "4321\n", "", None),
            ],
        ) as mock_start:
            st_launch = broker_mod.dispatch_request(
                {"op": "am_start", "package": "org.fdroid.fdroid"}, cfg
            )
        self.assertTrue(st_launch["ok"])
        self.assertTrue(st_launch["launched"])
        self.assertEqual(st_launch["pid"], 4321)
        self.assertEqual(
            mock_start.call_args_list[0].args[1],
            [
                "/system/bin/monkey",
                "-p",
                "org.fdroid.fdroid",
                "-c",
                "android.intent.category.LAUNCHER",
                "1",
            ],
        )

    def test_broker_wm_size_and_density_ops_reject_invalid_and_never_restart_session(self) -> None:
        for op in (
            "wm_size_get",
            "wm_size_set",
            "wm_size_reset",
            "wm_density_get",
            "wm_density_set",
            "wm_density_reset",
        ):
            self.assertIn(op, broker_mod.ALLOWED_OPS)

        # Verify broker rejects 0x0 / out-of-bounds / boolean dimensions fail-closed
        dummy_cfg = _dummy_broker_cfg()
        res_zero = broker_mod.dispatch_request({"op": "wm_size_set", "width": 0, "height": 0}, dummy_cfg)
        self.assertFalse(res_zero["ok"])
        self.assertEqual(res_zero["error_code"], "ERR_INVALID_ARG")

        res_dpi = broker_mod.dispatch_request({"op": "wm_density_set", "density": 50}, dummy_cfg)
        self.assertFalse(res_dpi["ok"])
        self.assertEqual(res_dpi["error_code"], "ERR_INVALID_ARG")

        # Verify resize daemon source never invokes waydroid session stop/start or systemctl restart
        src = DAEMON_PATH.read_text(encoding="utf-8")
        self.assertNotIn("session stop", src)
        self.assertNotIn("session start", src)
        self.assertNotIn("systemctl restart", src)

    def test_broker_multi_window_and_task_ops_allowlisted_and_validated(self) -> None:
        for op in (
            "multi_window_status",
            "multi_window_enable",
            "task_list",
            "task_resize",
            "task_focus",
        ):
            self.assertIn(op, broker_mod.ALLOWED_OPS)

        dummy_cfg = _dummy_broker_cfg()
        # Invalid task_id / inverted bounds rejected fail-closed
        res_bad_id = broker_mod.dispatch_request(
            {"op": "task_resize", "task_id": 0, "left": 0, "top": 0, "right": 800, "bottom": 600},
            dummy_cfg,
        )
        self.assertFalse(res_bad_id["ok"])
        self.assertEqual(res_bad_id["error_code"], "ERR_INVALID_ARG")

        res_bad_focus = broker_mod.dispatch_request({"op": "task_focus", "task_id": -5}, dummy_cfg)
        self.assertFalse(res_bad_focus["ok"])
        self.assertEqual(res_bad_focus["error_code"], "ERR_INVALID_ARG")

    def test_multi_window_coalescer_isolates_task_a_from_task_b_and_display(self) -> None:
        mwc = daemon_mod.MultiWindowResizeCoalescer(debounce_ms=150)
        # Task A (F-Droid) and Task B (Firefox) start with different bounds
        mwc.submit_window(
            "waydroid.org.fdroid.fdroid", 800, 600, left=0, top=0, package="org.fdroid.fdroid", now=1.00
        )
        mwc.submit_window(
            "waydroid.org.mozilla.firefox", 1024, 768, left=800, top=0, package="org.mozilla.firefox", now=1.00
        )
        ready0 = mwc.pop_ready_all(now=1.20)
        self.assertEqual(len(ready0), 2)

        # Rapidly resize ONLY Task A (20 drag events); Task B must remain untouched
        for i in range(20):
            mwc.submit_window(
                "waydroid.org.fdroid.fdroid",
                800 + i * 11,
                600 + i * 7,
                left=0,
                top=0,
                package="org.fdroid.fdroid",
                now=2.00 + i * 0.01,
            )
        # During debounce window: nothing emitted
        self.assertEqual(mwc.pop_ready_all(now=2.25), [])
        # After debounce: ONLY Task A emits 1 coalesced even-aligned update; Task B untouched
        ready1 = mwc.pop_ready_all(now=2.40)
        self.assertEqual(len(ready1), 1)
        self.assertEqual(ready1[0]["package"], "org.fdroid.fdroid")
        self.assertEqual(ready1[0]["width"] % 2, 0)
        self.assertEqual(ready1[0]["height"] % 2, 0)

    def test_hyprland_lua_mouse_drag_resize_binds_and_once_size_dry_run(self) -> None:
        hypr_src = HYPRLAND_LUA_PATH.read_text(encoding="utf-8")
        self.assertIn('hl.bind("SUPER + mouse:272", hl.dsp.window.drag(), { mouse = true })', hypr_src)
        self.assertIn('hl.bind("SUPER + mouse:273", hl.dsp.window.resize(), { mouse = true })', hypr_src)

        buf = io.StringIO()
        with unittest.mock.patch("sys.stdout", buf):
            rc = daemon_mod.main(["--once-size", "1281x721", "--dry-run"])
        self.assertEqual(rc, 0)
        payload = json.loads(buf.getvalue())
        self.assertTrue(payload["ok"])
        self.assertTrue(payload["dry_run"])
        self.assertEqual((payload["width"], payload["height"]), (1280, 720))


if __name__ == "__main__":
    unittest.main()
