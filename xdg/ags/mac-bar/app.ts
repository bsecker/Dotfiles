import app from "ags/gtk4/app"
import { Astal, Gtk } from "ags/gtk4"
import Pango from "gi://Pango"
import { execAsync, subprocess } from "ags/process"
import Gio from "gi://Gio"
import GLib from "gi://GLib"
import style from "./style.css"

declare const SRC: string

const scripts = `${SRC}/../../waybar/scripts`
const sink = "@DEFAULT_AUDIO_SINK@"
const backlight = GLib.getenv("AGS_BACKLIGHT_DEVICE") ?? "apple-panel-bl"

function run(...argv: string[]) {
  execAsync(argv).catch((error) => console.warn(`${argv[0]}: ${error}`))
}

function label(text: string, className = "control") {
  const widget = new Gtk.Label({ label: text })
  widget.add_css_class(className)
  return widget
}

function button(text: string, tooltip: string, onClick: () => void) {
  const widget = new Gtk.Button({ label: text, tooltip_text: tooltip, focusable: false })
  widget.add_css_class("control")
  widget.connect("clicked", onClick)
  return widget
}

function onRightClick(widget: Gtk.Widget, callback: () => void) {
  const click = new Gtk.GestureClick({ button: 3 })
  click.connect("released", callback)
  widget.add_controller(click)
}

function onScroll(widget: Gtk.Widget, callback: (up: boolean) => void) {
  const scroll = new Gtk.EventControllerScroll({ flags: Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.DISCRETE })
  scroll.connect("scroll", (_, _dx, dy) => {
    if (!dy) return false
    callback(dy < 0)
    return true
  })
  widget.add_controller(scroll)
}

function read(path: string) {
  try {
    const [, bytes] = GLib.file_get_contents(path)
    return new TextDecoder().decode(bytes).trim()
  } catch {
    return ""
  }
}

function findBattery() {
  const root = Gio.File.new_for_path("/sys/class/power_supply")
  try {
    const entries = root.enumerate_children("standard::name", Gio.FileQueryInfoFlags.NONE, null)
    try {
      for (let entry; (entry = entries.next_file(null));) {
        const path = root.get_child(entry.get_name()).get_path()
        if (path && read(`${path}/type`) === "Battery") return path
      }
    } finally {
      entries.close(null)
    }
  } catch {
    // Desktops and VMs may not expose power supplies.
  }
  return null
}

type Workspace = { id: number; idx: number; output: string | null; is_active: boolean }

function watchNiri(output: string, target: Gtk.Label, workspaces: Gtk.Box) {
  let refreshing = false
  let pending = false
  let previous = ""

  async function refresh() {
    if (refreshing) {
      pending = true
      return
    }
    refreshing = true
    try {
      const [workspaceJson, windowJson] = await Promise.all([
        execAsync(["niri", "msg", "-j", "workspaces"]),
        execAsync(["niri", "msg", "-j", "focused-window"]),
      ])
      const focused = JSON.parse(windowJson) as { app_id: string | null } | null
      target.set_label(focused?.app_id || "")
      target.set_visible(Boolean(focused?.app_id))

      const list = (JSON.parse(workspaceJson) as Workspace[])
        .filter((workspace) => workspace.output === output)
        .sort((a, b) => a.idx - b.idx)
      const key = list.map(({ id, idx, is_active }) => `${id}:${idx}:${is_active}`).join(",")
      if (key !== previous) {
        previous = key
        let child: Gtk.Widget | null
        while ((child = workspaces.get_first_child())) workspaces.remove(child)
        for (const workspace of list) {
          const dot = button(workspace.is_active ? "●" : "○", `Workspace ${workspace.idx}`, () =>
            run("niri", "msg", "action", "focus-workspace", String(workspace.idx)))
          dot.add_css_class("workspace")
          if (workspace.is_active) dot.add_css_class("active")
          workspaces.append(dot)
        }
      }
    } catch (error) {
      console.warn(`Niri status: ${error}`)
    } finally {
      refreshing = false
      if (pending) {
        pending = false
        void refresh()
      }
    }
  }

  const stream = subprocess(["niri", "msg", "-j", "event-stream"], (line) => {
    if (/^\{"(?:WorkspacesChanged|WorkspaceActivated|WindowsChanged|WindowOpenedOrChanged|WindowClosed|WindowFocusChanged)"\s*:/.test(line)) {
      void refresh()
    }
  })
  app.connect("shutdown", () => stream.kill())
}

function buildBar() {
  const monitors = app.get_monitors()
  const monitor = monitors.find((m) => m.get_connector() === "eDP-1") ?? monitors[0]
  if (!monitor) throw new Error("No monitor available for the AGS Mac bar")

  const anchor = Astal.WindowAnchor
  const window = new Astal.Window({
    application: app,
    name: "mac-bar",
    namespace: "ags-mac-bar",
    gdkmonitor: monitor,
    anchor: anchor.TOP | anchor.LEFT | anchor.RIGHT,
    layer: Astal.Layer.TOP,
    exclusivity: Astal.Exclusivity.EXCLUSIVE,
    margin_top: 16,
    margin_left: 16,
    margin_right: 16,
  })
  window.add_css_class("mac-bar")

  const layout = new Gtk.CenterBox({ height_request: 34 })
  const left = new Gtk.Box({ spacing: 6, halign: Gtk.Align.START, css_classes: ["pill"] })
  const right = new Gtk.Box({ spacing: 6, halign: Gtk.Align.END, css_classes: ["pill"] })
  layout.set_start_widget(left)
  layout.set_center_widget(new Gtk.Box({ width_request: 240, can_target: false }))
  layout.set_end_widget(right)
  window.set_child(layout)

  const apple = button("", "Applications · Right-click for power options", () => run("vicinae", "toggle"))
  apple.add_css_class("apple")
  onRightClick(apple, () => run(`${scripts}/power_menu.sh`))
  const focused = label("")
  focused.add_css_class("focused")
  focused.set_max_width_chars(28)
  focused.set_ellipsize(Pango.EllipsizeMode.END)
  focused.set_visible(false)
  const workspaces = new Gtk.Box()
  left.append(apple)
  left.append(focused)
  left.append(workspaces)
  watchNiri(monitor.get_connector() ?? "eDP-1", focused, workspaces)

  const bluetooth = button("", "Bluetooth", () => run("blueman-manager"))
  const network = button("󰤭", "Network settings", () => run("kitty", "-e", "nmtui"))
  const audioSettings = () => run("pavucontrol", "--tab=3")
  const volume = button("󰖁", "Volume · Scroll to adjust · Right-click for settings", () =>
    run("wpctl", "set-mute", sink, "toggle"))
  onRightClick(volume, audioSettings)
  onScroll(volume, (up) => run("wpctl", "set-volume", "-l", "1.0", sink, up ? "5%+" : "5%-"))
  const audio = button("󰓃", "Audio output settings", audioSettings)
  for (const widget of [bluetooth, network, volume, audio]) right.append(widget)

  const brightness = button("", "Brightness · Scroll to adjust", () => run(`${scripts}/brightness_picker.sh`, backlight))
  const backlightPath = `/sys/class/backlight/${backlight}`
  const maxBrightness = Number(read(`${backlightPath}/max_brightness`))
  if (maxBrightness > 0) {
    onScroll(brightness, (up) => run("brightnessctl", "--device", backlight, "set", up ? "+5%" : "5%-"))
    right.append(brightness)
  }

  const batteryPath = findBattery()
  const battery = label("")
  if (batteryPath) right.append(battery)

  const clock = new Gtk.MenuButton({ focusable: false, tooltip_text: "Calendar" })
  clock.add_css_class("clock")
  const calendar = new Gtk.Popover({ child: new Gtk.Calendar(), position: Gtk.PositionType.BOTTOM })
  clock.set_popover(calendar)
  right.append(clock)

  async function status(widget: Gtk.Button, fallback: string, ...argv: string[]) {
    const text = await execAsync(argv).catch(() => "")
    widget.set_label(text || fallback)
  }

  function refreshControls() {
    const now = GLib.DateTime.new_now_local()
    clock.set_label(now.format("%a %b %d  %I:%M %p") ?? "")
    void execAsync(["wpctl", "get-volume", sink]).then((text) => {
      const level = Math.round(Number(text.match(/Volume:\s+(\S+)/)?.[1]) * 100)
      const icon = level === 0 ? "" : level < 50 ? "" : ""
      volume.set_label(text.includes("[MUTED]") || !Number.isFinite(level) ? "󰖁" : `${icon} ${level}%`)
    }).catch(() => volume.set_label("󰖁"))

    if (maxBrightness > 0) {
      const level = Math.round(Number(read(`${backlightPath}/brightness`)) / maxBrightness * 100)
      brightness.set_label(`${level < 34 ? "󰃞" : level < 67 ? "󰃟" : "󰃠"} ${level}%`)
    }
    if (batteryPath) {
      const capacity = read(`${batteryPath}/capacity`)
      battery.set_visible(capacity !== "")
      if (capacity !== "") {
        const level = Number(capacity)
        const state = read(`${batteryPath}/status`)
        const icon = state === "Charging" ? "󰂄" : state === "Full" || state === "Not charging" ? ""
          : ["", "", "", "", ""][Math.min(4, Math.floor(level / 20))]
        battery.set_label(`${level}%  ${icon}`)
        if (level <= 15) battery.add_css_class("critical")
        else battery.remove_css_class("critical")
        if (level > 15 && level <= 30) battery.add_css_class("warning")
        else battery.remove_css_class("warning")
      }
    }
    return GLib.SOURCE_CONTINUE
  }

  function refreshConnections() {
    void status(bluetooth, "", `${scripts}/bluetooth_status.sh`)
    void status(network, "󰤭", `${scripts}/network_status.sh`)
    return GLib.SOURCE_CONTINUE
  }

  refreshControls()
  refreshConnections()
  GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 1, refreshControls)
  GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 5, refreshConnections)
  window.present()
}

app.start({ instanceName: "mac-bar", css: style, main: buildBar })
