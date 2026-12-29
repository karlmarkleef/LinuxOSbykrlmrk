pragma Singleton
import QtQuick

QtObject {
    // Core LEOS Dark + Mark Lime palette (exact tokens from desktop/leos-design)
    readonly property color bg: "#0c120e"
    readonly property color surface: "#141c17"
    readonly property color surfaceAlt: "#1b2620"
    readonly property color surfaceHigh: "#233129"
    readonly property color border: "#2d3d33"

    readonly property color text: "#f1f7f1"
    readonly property color textMuted: "#a2b5a7"

    readonly property color accent: "#b7f171"
    readonly property color accentHover: "#c9ff8a"
    readonly property color accentPressed: "#a2dc5c"
    readonly property color accentText: "#102008"
    readonly property color accentBg: "#1c2b16"
    readonly property color accentBorder: "#537530"

    readonly property color teal: "#62d9c4"
    readonly property color tealBg: "#122825"
    readonly property color tealBorder: "#295e56"

    readonly property color success: "#7bd88f"
    readonly property color successBg: "#14291c"
    readonly property color successBorder: "#2d6340"

    readonly property color warning: "#f2c14e"
    readonly property color warningBg: "#2b2414"
    readonly property color warningBorder: "#665222"

    readonly property color danger: "#ff827d"
    readonly property color dangerHover: "#ff9b97"
    readonly property color dangerText: "#2a0909"
    readonly property color dangerBg: "#2b1617"
    readonly property color dangerBorder: "#6e3232"

    // Typography
    readonly property string fontFamily: "Inter"
    readonly property string monoFontFamily: "JetBrains Mono"
    readonly property int fontH1: 28
    readonly property int fontH2: 22
    readonly property int fontH3: 16
    readonly property int fontBody: 14
    readonly property int fontSmall: 12
    readonly property int fontCaption: 11

    // Corner radii
    readonly property int radiusInput: 10
    readonly property int radiusButton: 10
    readonly property int radiusBanner: 12
    readonly property int radiusCard: 16
    readonly property int radiusPill: 999

    // Spacing scale
    readonly property int space1: 4
    readonly property int space2: 8
    readonly property int space3: 12
    readonly property int space4: 16
    readonly property int space5: 24
    readonly property int space6: 32
}
