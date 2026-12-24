//@ pragma ShellId yaswitch-picker

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import Quickshell.Widgets

ShellRoot {
    id: root

    readonly property string dataDir: Quickshell.env("YASWITCH_PICKER_DIR")
    readonly property var themes: JSON.parse(themesFile.text())
    property string filter: ""
    property bool filtering: false
    readonly property var matches: {
        const needle = filter.trim().toLowerCase();
        return themes.filter(theme => theme.name.toLowerCase().includes(needle));
    }
    property int selected: Math.max(0, themes.findIndex(theme => theme.active))
    // Kept while a filter matches nothing, so the overlay does not lose its colours.
    property var highlighted: themes[selected]
    readonly property var palette: highlighted.palette
    property bool closing: false
    readonly property size thumbnailSize: Qt.size(480, 270)

    settings.watchFiles: false

    function finish(result) {
        if (closing)
            return;
        closing = true;
        resultFile.setText(result);
        content.opacity = 0;
        quitTimer.start();
    }

    function apply() {
        if (matches.length > 0)
            finish(String(themes.indexOf(matches[selected])));
    }

    function select(index) {
        selected = index;
        highlighted = matches[index];
    }

    function step(delta) {
        const count = matches.length;
        if (count > 0)
            select((selected + delta + count) % count);
    }

    function stepRow(delta) {
        const row = Math.floor(selected / grid.columns) + delta;
        if (row >= 0 && row * grid.columns < matches.length)
            select(Math.min(selected + delta * grid.columns, matches.length - 1));
    }

    function setFilter(text) {
        filter = text;
        if (matches.length > 0)
            select(Math.max(0, matches.indexOf(highlighted)));
    }

    function keepLoaded(source) {
        for (let i = 0; i < loaded.count; i++) {
            if (loaded.get(i).url === String(source))
                return;
        }
        loaded.append({ url: String(source) });
    }

    function handleKey(event) {
        event.accepted = true;
        switch (event.key) {
        case Qt.Key_Escape: return finish("cancel");
        case Qt.Key_Return:
        case Qt.Key_Enter: return apply();
        case Qt.Key_Left:
        case Qt.Key_Backtab: return step(-1);
        case Qt.Key_Right:
        case Qt.Key_Tab: return step(1);
        case Qt.Key_Up: return stepRow(-1);
        case Qt.Key_Down: return stepRow(1);
        case Qt.Key_Backspace:
            if (filter === "")
                filtering = false;
            return setFilter(filter.slice(0, -1));
        }

        const modifiers = Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier;
        if (event.modifiers & modifiers || event.text === "" || event.text < " ")
            return;

        // hjkl move until a filter is open; "/" opens one for names starting with them.
        if (!filtering) {
            switch (event.text) {
            case "h": return step(-1);
            case "l": return step(1);
            case "k": return stepRow(-1);
            case "j": return stepRow(1);
            }
            filtering = true;
            if (event.text === "/" || event.text === " ")
                return;
        }
        setFilter(filter + event.text);
    }

    FileView {
        id: themesFile
        path: root.dataDir + "/themes.json"
        blockLoading: true
    }

    FileView {
        id: resultFile
        path: root.dataDir + "/result"
        preload: false
        blockWrites: true
    }

    IpcHandler {
        target: "picker"
        function cancel(): void {
            root.finish("cancel");
        }
    }

    // If yaswitch is killed, nothing would apply the choice, so do not stay behind.
    FileView {
        id: parentProcess
        path: "/proc/" + Quickshell.env("YASWITCH_PICKER_PID") + "/comm"
        printErrors: false
        onLoadFailed: Qt.quit()
    }

    Timer {
        interval: 500
        running: true
        repeat: true
        onTriggered: parentProcess.reload()
    }

    Timer {
        id: quitTimer
        interval: 120
        onTriggered: Qt.quit()
    }

    PanelWindow {
        id: win

        anchors { top: true; bottom: true; left: true; right: true }
        color: "transparent"
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
        WlrLayershell.namespace: "yaswitch-picker"
        // The output was unplugged. Staying alive unseen would swallow the next press.
        onBackingWindowVisibleChanged: if (!backingWindowVisible) root.finish("cancel")

        Item {
            id: content

            anchors.fill: parent
            focus: true
            opacity: 0
            Component.onCompleted: opacity = 1
            Keys.onPressed: event => root.handleKey(event)

            Behavior on opacity { NumberAnimation { duration: 110 } }

            // Holds on to decoded thumbnails, so cards that a filter brings back do not flash.
            Repeater {
                model: ListModel { id: loaded }
                Image {
                    required property string url
                    visible: false
                    source: url
                    sourceSize: root.thumbnailSize
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                }
            }

            Rectangle {
                anchors.fill: parent
                color: "black"
                opacity: 0.35
            }

            MouseArea {
                anchors.fill: parent
                onClicked: root.finish("cancel")
            }

            Rectangle {
                anchors {
                    left: gridArea.left; right: gridArea.right; top: search.top; bottom: hint.bottom
                    leftMargin: -16; rightMargin: -16; topMargin: -28; bottomMargin: -22
                }
                radius: 24
                color: root.palette.base00
                border.width: 1
                border.color: root.palette.base02
                Behavior on color { ColorAnimation { duration: 160 } }
                // A click between two cards is a miss, not a wish to cancel.
                MouseArea { anchors.fill: parent }
            }

            Rectangle {
                id: search

                anchors { bottom: gridArea.top; bottomMargin: 20; horizontalCenter: parent.horizontalCenter }
                width: Math.min(420, parent.width - 48)
                height: 46
                radius: height / 2
                color: root.palette.base01
                border.width: root.filtering ? 2 : 1
                border.color: root.filtering ? root.palette.base0D : root.palette.base02
                Behavior on color { ColorAnimation { duration: 160 } }

                Text {
                    anchors { left: parent.left; right: counter.left; margins: 20; verticalCenter: parent.verticalCenter }
                    text: root.filtering ? root.filter + "▏" : "Type to filter themes"
                    textFormat: Text.PlainText
                    elide: Text.ElideLeft
                    font.pixelSize: 16
                    color: root.palette.base05
                    opacity: root.filtering ? 1 : 0.8
                }

                Text {
                    id: counter
                    anchors { right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
                    text: (root.matches.length ? root.selected + 1 : 0) + " / " + root.matches.length
                    font.pixelSize: 14
                    color: root.palette.base05
                    opacity: 0.8
                }
            }

            Item {
                id: gridArea

                readonly property int total: root.themes.length
                readonly property real cardWidth: Math.min(total === 1 ? 460 : total <= 3 ? 380 : 300, win.width - 72)
                readonly property real cellWidth: cardWidth + 24
                readonly property real cellHeight: Math.round(cardWidth * 9 / 16) + 66 + 24
                readonly property int fitting: Math.max(1, Math.floor((win.width - 48) / cellWidth))
                readonly property int columns: Math.min(fitting, 5, total <= 5 ? total : Math.ceil(Math.sqrt(total * 1.5)))
                readonly property int rows: Math.min(Math.ceil(total / columns), Math.max(1, Math.floor((win.height - 200) / cellHeight)))

                anchors.centerIn: parent
                anchors.verticalCenterOffset: 18
                width: columns * cellWidth
                height: rows * cellHeight

                GridView {
                    id: grid

                    readonly property int columns: Math.max(1, Math.min(gridArea.columns, root.matches.length))
                    // Keeps the selected row in view, without animating while the layout settles.
                    function settle() {
                        scroll.stop();
                        forceLayout();
                        positionViewAtIndex(root.selected, GridView.Contain);
                    }

                    // GridView moves its origin when rows are filtered out, so it works out the target itself.
                    function reveal() {
                        scroll.stop();
                        const from = contentY;
                        positionViewAtIndex(root.selected, GridView.Contain);
                        const to = contentY;
                        if (to === from)
                            return;
                        contentY = from;
                        scroll.to = to;
                        scroll.start();
                    }

                    anchors.horizontalCenter: parent.horizontalCenter
                    width: columns * cellWidth
                    height: Math.min(parent.height, Math.ceil(root.matches.length / columns) * cellHeight)
                    cellWidth: gridArea.cellWidth
                    cellHeight: gridArea.cellHeight
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: ScriptModel { values: root.matches }
                    delegate: card
                    onWidthChanged: Qt.callLater(settle)
                    onHeightChanged: Qt.callLater(settle)

                    NumberAnimation { id: scroll; target: grid; property: "contentY"; duration: 140; easing.type: Easing.OutCubic }

                    Connections {
                        target: root
                        function onSelectedChanged() { grid.reveal(); }
                        function onMatchesChanged() { Qt.callLater(grid.settle); }
                    }
                }

                Rectangle {
                    visible: grid.contentHeight > grid.height + 1
                    x: grid.x + grid.width + 8
                    y: grid.visibleArea.yPosition * grid.height
                    width: 4
                    height: grid.visibleArea.heightRatio * grid.height
                    radius: 2
                    color: root.palette.base05
                    opacity: 0.4
                }
            }

            Text {
                visible: root.matches.length === 0
                anchors.centerIn: gridArea
                width: Math.min(600, parent.width - 48)
                horizontalAlignment: Text.AlignHCenter
                text: "No theme matches “" + root.filter + "”"
                textFormat: Text.PlainText
                elide: Text.ElideRight
                font.pixelSize: 20
                color: root.palette.base05
            }

            Text {
                id: hint
                anchors { top: gridArea.bottom; topMargin: 16; horizontalCenter: parent.horizontalCenter }
                text: "←↓↑→ or hjkl move     Enter apply     / filter     Esc cancel"
                font.pixelSize: 14
                color: root.palette.base05
                opacity: 0.8
            }
        }
    }

    Component {
        id: card

        Item {
            id: cell

            required property var modelData
            required property int index
            readonly property var colors: modelData.palette
            readonly property bool current: index === root.selected

            width: gridArea.cellWidth
            height: gridArea.cellHeight

            Rectangle {
                anchors { fill: parent; margins: 12 }
                radius: 14
                color: cell.colors.base01
                border.width: cell.current ? 3 : 1
                border.color: cell.current ? cell.colors.base0D : cell.colors.base02
                scale: cell.current ? 1.04 : 1
                Behavior on scale { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }

                ClippingRectangle {
                    id: preview

                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 6 }
                    height: parent.height - 72
                    radius: 9
                    color: cell.colors.base00

                    // Stands in while the wallpaper loads and when it cannot be read.
                    Column {
                        anchors.centerIn: parent
                        spacing: 10
                        Repeater {
                            model: [["base0D", 120], ["base0B", 170], ["base0E", 90]]
                            Rectangle {
                                required property var modelData
                                width: modelData[1]
                                height: 8
                                radius: 4
                                color: cell.colors[modelData[0]]
                                opacity: 0.6
                            }
                        }
                        Text {
                            visible: wallpaper.status === Image.Error
                            text: "Wallpaper unavailable"
                            font.pixelSize: 12
                            color: cell.colors.base05
                        }
                    }

                    Image {
                        id: wallpaper

                        anchors.fill: parent
                        source: "file://" + cell.modelData.wallpaper.split("/").map(encodeURIComponent).join("/")
                        sourceSize: root.thumbnailSize
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        onStatusChanged: if (status === Image.Ready) root.keepLoaded(source)
                    }

                    Rectangle {
                        visible: cell.modelData.active
                        anchors { top: parent.top; right: parent.right; margins: 8 }
                        width: badge.implicitWidth + 20
                        height: 24
                        radius: 12
                        color: cell.colors.base0D
                        Text {
                            id: badge
                            anchors.centerIn: parent
                            text: "✓ Active"
                            font { pixelSize: 12; bold: true }
                            color: cell.colors.base00
                        }
                    }
                }

                Text {
                    anchors { left: parent.left; right: parent.right; top: preview.bottom; leftMargin: 14; rightMargin: 14; topMargin: 8 }
                    text: cell.modelData.name
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    maximumLineCount: 1
                    font { pixelSize: 16; bold: cell.current }
                    color: cell.colors.base05
                }

                ClippingRectangle {
                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 14; rightMargin: 14; bottomMargin: 14 }
                    height: 10
                    radius: 5
                    color: "transparent"
                    Row {
                        Repeater {
                            model: ["base08", "base09", "base0A", "base0B", "base0C", "base0D", "base0E", "base0F"]
                            Rectangle {
                                required property string modelData
                                width: (gridArea.cardWidth - 28) / 8
                                height: 10
                                color: cell.colors[modelData]
                            }
                        }
                    }
                }

                MouseArea {
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onPositionChanged: mouse => pointer.moved(mapToItem(content, mouse.x, mouse.y), cell.index)
                    onClicked: {
                        root.select(cell.index);
                        root.apply();
                    }
                }
            }
        }
    }

    // Selects on real pointer movement only: opening the overlay or scrolling a
    // card under a resting pointer must not steal the selection.
    QtObject {
        id: pointer
        property var last: null
        function moved(point, index) {
            if (last && (last.x !== point.x || last.y !== point.y))
                root.select(index);
            last = point;
        }
    }
}
