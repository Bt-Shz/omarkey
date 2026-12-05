import QtQuick
import Quickshell

Item {
    property var shell: null
    property var manifest: null
    property var pluginRegistry: null
    property var barWidgetRegistry: null
    property string omarchyPath: ""

    function open(payloadJson) {
        Quickshell.execDetached(["omarchy-launch-tui", "omarchy-keylayers", "--plugin-version", "0.1.0"])
    }

    function close() {}
}
