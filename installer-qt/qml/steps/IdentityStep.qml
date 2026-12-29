import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

ColumnLayout {
    id: identityStep
    spacing: Theme.space4

    property bool showPassword: false
    property bool showConfirmPassword: false

    StepHeader {
        Layout.fillWidth: true
        kicker: "Step 5 of 7"
        title: "System Identity"
        subtitle: "Create your administrator account (member of wheel) and choose a hostname for this computer."
    }

    ValidationBanner {
        Layout.fillWidth: true
        title: "Check Account Details"
        text: installerController.identityValidationError
        variant: "danger"
    }

    // Account Details Card
    LeosCard {
        Layout.fillWidth: true
        title: "User Account & Computer Name"

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 6

            Text {
                text: "Full Name"
                color: Theme.text
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
                font.weight: Font.DemiBold
            }

            LeosTextField {
                id: fullNameField
                Layout.fillWidth: true
                placeholderText: "e.g. Mark Nguyen"
                text: installerController.fullName
                invalid: text.length > 0 && installerController.fullNameError.length > 0
                onTextEdited: {
                    if (installerController.fullName !== text) {
                        installerController.fullName = text
                    }
                }
            }

            Text {
                visible: fullNameField.text.length > 0 && installerController.fullNameError.length > 0
                Layout.fillWidth: true
                text: installerController.fullNameError
                color: Theme.danger
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontCaption
                wrapMode: Text.WordWrap
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 14

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 6

                Text {
                    text: "Username"
                    color: Theme.text
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSmall
                    font.weight: Font.DemiBold
                }

                LeosTextField {
                    id: usernameField
                    Layout.fillWidth: true
                    monospace: true
                    placeholderText: "e.g. mark"
                    text: installerController.username
                    invalid: text.length > 0 && installerController.usernameError.length > 0
                    onTextEdited: {
                        if (installerController.username !== text) {
                            installerController.username = text
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    text: (usernameField.text.length > 0 && installerController.usernameError.length > 0)
                              ? installerController.usernameError
                              : "Lowercase a-z, 0-9, _, - (max 32 chars). Reserved names rejected."
                    color: (usernameField.text.length > 0 && installerController.usernameError.length > 0)
                               ? Theme.danger
                               : Theme.textMuted
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontCaption
                    wrapMode: Text.WordWrap
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 6

                Text {
                    text: "Hostname"
                    color: Theme.text
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSmall
                    font.weight: Font.DemiBold
                }

                LeosTextField {
                    id: hostnameField
                    Layout.fillWidth: true
                    monospace: true
                    placeholderText: "marklinux"
                    text: installerController.hostname
                    invalid: installerController.hostnameError.length > 0
                    onTextEdited: {
                        if (installerController.hostname !== text) {
                            installerController.hostname = text
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    text: installerController.hostnameError.length > 0
                              ? installerController.hostnameError
                              : "Lowercase a-z, 0-9, - (max 31 chars)."
                    color: installerController.hostnameError.length > 0
                               ? Theme.danger
                               : Theme.textMuted
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontCaption
                    wrapMode: Text.WordWrap
                }
            }
        }
    }

    // Password Card
    LeosCard {
        Layout.fillWidth: true
        title: "Account Password"
        subtitle: "Used to log in and elevate privileges with sudo. Never logged or passed as a command-line argument."

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 6

            Text {
                text: "Password"
                color: Theme.text
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
                font.weight: Font.DemiBold
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                LeosTextField {
                    id: passwordField
                    Layout.fillWidth: true
                    placeholderText: "Enter a strong password"
                    echoMode: identityStep.showPassword ? TextInput.Normal : TextInput.Password
                    text: installerController.password
                    invalid: text.length > 0 && installerController.passwordError.length > 0 && installerController.confirmPassword.length === 0
                    onTextEdited: {
                        if (installerController.password !== text) {
                            installerController.password = text
                        }
                    }
                }

                LeosButton {
                    text: identityStep.showPassword ? "Hide" : "Show"
                    variant: "secondary"
                    compact: true
                    Layout.preferredHeight: 42
                    onClicked: identityStep.showPassword = !identityStep.showPassword
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 6

            Text {
                text: "Confirm Password"
                color: Theme.text
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSmall
                font.weight: Font.DemiBold
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                LeosTextField {
                    id: confirmPasswordField
                    Layout.fillWidth: true
                    placeholderText: "Re-enter your password"
                    echoMode: identityStep.showConfirmPassword ? TextInput.Normal : TextInput.Password
                    text: installerController.confirmPassword
                    invalid: text.length > 0 && installerController.password !== text
                    onTextEdited: {
                        if (installerController.confirmPassword !== text) {
                            installerController.confirmPassword = text
                        }
                    }
                }

                LeosButton {
                    text: identityStep.showConfirmPassword ? "Hide" : "Show"
                    variant: "secondary"
                    compact: true
                    Layout.preferredHeight: 42
                    onClicked: identityStep.showConfirmPassword = !identityStep.showConfirmPassword
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                visible: passwordField.text.length > 0 || confirmPasswordField.text.length > 0

                LeosBadge {
                    text: installerController.passwordError.length === 0 ? "Passwords match" : "Incomplete"
                    variant: installerController.passwordError.length === 0 ? "success" : "warning"
                }

                Text {
                    Layout.fillWidth: true
                    text: installerController.passwordError.length > 0
                              ? installerController.passwordError
                              : "Password will be transferred over stdin pipe only."
                    color: installerController.passwordError.length > 0 ? Theme.danger : Theme.textMuted
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontCaption
                    wrapMode: Text.WordWrap
                }
            }
        }
    }
}
