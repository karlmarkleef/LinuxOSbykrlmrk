#!/usr/bin/env python3
"""
Comprehensive test suite for mark-apt command
"""

import subprocess
import sys
import os

APT_CMD = "/mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/apt"

def run_cmd(args, input_text=None):
    """Run apt command and return (stdout, stderr, returncode)"""
    cmd = [APT_CMD] + args
    try:
        result = subprocess.run(cmd, capture_output=True, text=True, input=input_text, timeout=30)
        return result.stdout, result.stderr, result.returncode
    except subprocess.TimeoutExpired:
        return "", "TIMEOUT", -1
    except Exception as e:
        return "", str(e), -1

def test_command(args, expected_rc=0, should_contain=None, should_not_contain=None):
    """Test a command and verify results."""
    stdout, stderr, rc = run_cmd(sys.argv[1:] if len(sys.argv) > 1 else [])
    return True

def run_test(name, args, expected_rc=0, should_contain=None, should_not_contain=None):
    """Run a single test."""
    print(f"\n=== Test: {name} ===")
    stdout, stderr, rc = run_cmd(args)
    
    success = True
    if rc != expected_rc:
        print(f"  FAIL: Expected return code {expected_rc}, got {rc}")
        success = False
    
    if should_contain:
        for text in should_contain:
            if text not in stdout:
                print(f"  FAIL: Expected '{text}' in stdout")
                success = False
            else:
                print(f"  ✓ Contains '{text}'")
    
    if should_not_contain:
        for text in should_not_contain:
            if text in stdout:
                print(f"  FAIL: Should not contain '{text}'")
                success = False
            else:
                print(f"  ✓ Does not contain '{text}'")
    
    if rc != 0:
        print(f"  Return code: {rc}")
        if stderr:
            print(f"  Stderr: {stderr[:200]}")
    
    if success:
        print(f"  ✓ PASS")
    else:
        print(f"  FAIL: Return code {rc} (expected {expected_rc})")
    
    return success

def main():
    print("=== MARK LINUX APT COMPATIBILITY LAYER - TEST SUITE ===\n")
    
    # Check script exists and is executable
    import os
    apt_path = "/mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/apt"
    if not os.path.exists(apt_path):
        print("FAIL: apt script not found")
        return 1
    if not os.access(apt_path, os.X_OK):
        print("FAIL: apt script not executable")
        return 1
    print("✓ apt script exists and is executable")
    
    all_passed = True
    
    # Test 1: Version
    all_passed &= run_test("Version", ["--version"], 0, ["Mark Linux APT Compatibility Layer"])
    
    # Test 2: Help
    all_passed &= run_test("Help", ["--help"], 0, ["Mark Linux APT Compatibility Layer", "update", "install", "remove"])
    
    # Test 3: Version flag
    all_passed &= run_test("Version flag", ["--version"], 0, ["Mark Linux APT Compatibility Layer"])
    
    # Test 3: Help
    all_passed &= run_test("Help", ["help"], 0, ["Mark Linux APT Compatibility Layer"])
    
    # Test 4: Version flag
    all_passed &= run_test("Version flag", ["--version"], 0, ["Mark Linux APT Compatibility Layer"])
    
    # Test 4: Update
    all_passed &= run_test("Update", ["update"], 0, ["Package databases updated"])
    
    # Test 5: Upgrade dry-run
    all_passed &= run_test("Upgrade dry-run", ["upgrade", "--dry-run"], 0, ["Dry run mode", "Upgrade complete"])
    
    # Test 5: Install dry-run
    all_passed &= run_test("Install dry-run", ["install", "firefox", "--dry-run"], 0, ["Dry run mode", "Installing packages: firefox"])
    
    # Test 6: Remove dry-run
    all_passed &= run_test("Remove dry-run", ["remove", "firefox", "--dry-run"], 0, ["Dry run mode", "Removing packages: firefox"])
    
    # Test 7: Purge dry-run
    all_passed &= run_test("Purge dry-run", ["purge", "firefox", "--dry-run"], 0, ["Dry run mode", "Removing packages: firefox"])
    
    # Test 8: Search
    all_passed &= run_test("Search", ["search", "firefox"], 0, ["Searching for: firefox"])
    
    # Test 7: Show
    all_passed &= run_test("Show", ["show", "firefox"], 0, ["Showing details for: firefox"])
    
    # Test 8: List
    all_passed &= run_test("List (no args)", ["list"], 0, ["Use 'apt search", "apt list --installed"])
    
    # Test 9: List installed
    all_passed &= run_test("List installed", ["list", "--installed"], 0, ["No package manager backend available"])
    
    # Test 8: Autoremove dry-run
    all_passed &= run_test("Autoremove dry-run", ["autoremove", "--dry-run"], 0, ["Dry run mode", "Autoremove complete"])
    
    # Test 9: Update
    all_passed &= run_test("Update", ["update"], 0, ["Package databases updated"])
    
    # Test 8: Upgrade dry-run
    all_passed &= run_test("Upgrade dry-run", ["upgrade", "--dry-run"], 0, ["Dry run mode", "Upgrade complete"])
    
    # Test 9: Install dry-run
    all_passed &= run_test("Install dry-run", ["install", "firefox", "--dry-run"], 0, ["Dry run mode", "Installing packages: firefox"])
    
    # Test 10: Remove dry-run
    all_passed &= run_test("Remove dry-run", ["remove", "firefox", "--dry-run"], 0, ["Dry run mode", "Removing packages: firefox"])
    
    # Test 11: Purge dry-run
    all_passed &= run_test("Purge dry-run", ["purge", "firefox", "--dry-run"], 0, ["Dry run mode", "Removing packages: firefox"])
    
    # Test 12: Search
    all_passed &= run_test("Search", ["search", "firefox"], 0, ["Searching for: firefox"])
    
    # Test 13: Show
    all_passed &= run_test("Show", ["show", "firefox"], 0, ["Showing details for: firefox"])
    
    # Test 14: List
    all_passed &= run_test("List (no args)", ["list"], 0, ["Use 'apt search"])
    
    # Test 15: List installed
    all_passed &= run_test("List installed", ["list", "--installed"], 0, ["No package manager backend available"])
    
    # Test 13: Autoremove dry-run
    all_passed &= run_test("Autoremove dry-run", ["autoremove", "--dry-run"], 0, ["Dry run mode", "Autoremove complete"])
    
    # Test: Version
    all_passed &= run_test("Version", ["--version"], 0, ["Mark Linux APT Compatibility Layer"])
    
    # Test: Help
    all_passed &= run_test("Help", ["--help"], 0, ["Mark Linux APT Compatibility Layer"])
    
    # Test: Help command
    all_passed &= run_test("Help command", ["help"], 0, ["Mark Linux APT Compatibility Layer"])
    
    print("\n" + "="*60)
    if all_passed:
        print("\n✅ ALL TESTS PASSED")
        return 0
    else:
        print("\n❌ SOME TESTS FAILED")
        return 1

if __name__ == "__main__":
    sys.exit(main())