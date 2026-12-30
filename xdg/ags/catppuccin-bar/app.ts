import app from "ags/gtk4/app"
import { Astal, Gtk } from "ags/gtk4"
import { execAsync, subprocess } from "ags/process"
import { interval } from "ags/time"
import Gdk from "gi://Gdk?version=4.0"
import GLib from "gi://GLib"
import System from "system"
import Battery from "gi://AstalBattery"
import Bluetooth from "gi://AstalBluetooth"
import Brightness from "gi://AstalBrightness"
import Network from "gi://AstalNetwork"
import Wp from "gi://AstalWp"
import latte from "./palettes/latte.css"
import frappe from "./palettes/frappe.css"
import macchiato from "./palettes/macchiato.css"
import mocha from "./palettes/mocha.css"
import style from "./style.css"

const palettes: Record<string, string> = { latte, frappe, macchiato, mocha }
const flavor = GLib.getenv("AGS_FLAVOR") ?? "mocha"
const backlight = GLib.getenv("AGS_BACKLIGHT_DEVICE")
const ultrawideAspectRatio = 2.3 // Includes 21:9 and 32:9, but not 16:9 or 16:10.
const percent = (value: number) => Math.round(value * 100)
const clamp = (value: number, min = 0) => Math.min(1, Math.max(min, value))

function run(...argv: string[]) {
  return execAsync(argv).catch((error) => console.warn(`${argv[0]}: ${error}`))
}

type BarContext = {
  orientation: Gtk.Orientation
  popoverPosition: Gtk.PositionType
  cleanup: (() => void)[]
}

function capsule({ orientation }: BarContext, ...children: Gtk.Widget[]) {
  const box = new Gtk.Box({ orientation, css_classes: ["capsule"] })
  for (const child of children) box.append(child)
  return box
}

function indicator({ orientation }: BarContext, name: string, iconName: string) {
  const box = new Gtk.Box({ orientation, spacing: orientation === Gtk.Orientation.VERTICAL ? 2 : 5, css_classes: ["indicator", name] })
  const icon = new Gtk.Image({ icon_name: iconName, pixel_size: 14 })
  const label = new Gtk.Label({ visible: false, justify: Gtk.Justification.CENTER })
  box.append(icon)
  box.append(label)
  return {
    box, icon,
    text(value: string) {
      label.label = value
      label.visible = value !== ""
    },
  }
}

function button(child: Gtk.Widget, click: () => void) {
  const widget = new Gtk.Button({ child, css_classes: ["control"] })
  widget.connect("clicked", click)
  return widget
}

function scroll(widget: Gtk.Widget, adjust: (step: number) => void) {
  const controller = new Gtk.EventControllerScroll({
    flags: Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.DISCRETE,
  })
  controller.connect("scroll", (_, _dx, dy) => {
    if (!dy) return false
    adjust(dy < 0 ? 0.05 : -0.05)
    return true
  })
  widget.add_controller(controller)
}

type Workspace = {
  id: number
  idx: number
  name: string | null
  output: string | null
  is_active: boolean
  is_focused: boolean
  is_urgent: boolean
}

type NiriEvent = {
  WorkspacesChanged?: { workspaces: Workspace[] }
  WorkspaceActivated?: { id: number; focused: boolean }
  WorkspaceUrgencyChanged?: { id: number; urgent: boolean }
}

function workspaceSwitcher(output: string | null, bar: BarContext) {
  const box = capsule(bar)
  box.add_css_class("workspaces")
  let workspaces: Workspace[] = []
  let buttons = new Map<number, Gtk.Button>()
  let stopping = false

  function sync() {
    for (const workspace of workspaces) {
      const widget = buttons.get(workspace.id)
      if (!widget) continue
      if (workspace.is_active) widget.add_css_class("active")
      else widget.remove_css_class("active")
      if (workspace.is_urgent) widget.add_css_class("urgent")
      else widget.remove_css_class("urgent")
    }
  }

  // The event stream starts with a complete workspace snapshot, then sends deltas.
  const stream = subprocess(["niri", "msg", "--json", "event-stream"], (line) => {
    const event: NiriEvent = JSON.parse(line)
    if (event.WorkspacesChanged) {
      workspaces = event.WorkspacesChanged.workspaces
      buttons = new Map()
      let child: Gtk.Widget | null
      while ((child = box.get_first_child())) box.remove(child)
      const list = workspaces.filter((ws) => !output || ws.output === output).sort((a, b) => a.idx - b.idx)
      for (const ws of list) {
        const dot = new Gtk.Box({
          css_classes: ["dot"],
          halign: Gtk.Align.CENTER,
          valign: Gtk.Align.CENTER,
        })
        const widget = button(dot, async () => {
          try {
            if (ws.output && !workspaces.some((w) => w.output === ws.output && w.is_focused)) {
              await execAsync(["niri", "msg", "action", "focus-monitor", ws.output])
            }
            await execAsync(["niri", "msg", "action", "focus-workspace", String(ws.idx)])
          } catch (error) {
            console.warn(`Niri workspace: ${error}`)
          }
        })
        widget.add_css_class("workspace")
        widget.tooltip_text = ws.name ? `Workspace ${ws.idx}: ${ws.name}` : `Workspace ${ws.idx}`
        buttons.set(ws.id, widget)
        box.append(widget)
      }
    } else if (event.WorkspaceActivated) {
      const { id, focused } = event.WorkspaceActivated
      const active = workspaces.find((ws) => ws.id === id)
      for (const ws of workspaces) {
        if (ws.output === active?.output) ws.is_active = ws.id === id
        if (focused) ws.is_focused = ws.id === id
      }
    } else if (event.WorkspaceUrgencyChanged) {
      const { id, urgent } = event.WorkspaceUrgencyChanged
      const ws = workspaces.find((ws) => ws.id === id)
      if (ws) ws.is_urgent = urgent
    } else return
    sync()
  })
  stream.connect("exit", () => {
    if (!stopping) {
      // Let the user service reconnect to Niri rather than showing stale buttons.
      console.error("Niri event stream disconnected")
      System.exit(1)
    }
  })
  bar.cleanup.push(() => {
    stopping = true
    stream.kill()
  })
  return box
}

function bluetoothStatus(bar: BarContext) {
  const bt = Bluetooth.get_default()
  const item = indicator(bar, "bluetooth", "bluetooth-disabled-symbolic")
  const widget = button(item.box, () => run("blueman-manager"))
  function update() {
    item.icon.icon_name = bt.is_connected ? "bluetooth-active-symbolic"
      : bt.is_powered ? "bluetooth-disconnected-symbolic" : "bluetooth-disabled-symbolic"
    widget.tooltip_text = bt.is_connected ? "Bluetooth connected" : bt.is_powered ? "Bluetooth on" : "Bluetooth off"
    widget.sensitive = !!bt.adapter
  }
  for (const signal of ["notify::is-powered", "notify::is-connected", "adapter-added", "adapter-removed"]) {
    const id = bt.connect(signal, update)
    bar.cleanup.push(() => bt.disconnect(id))
  }
  update()
  return widget
}

function networkStatus(bar: BarContext) {
  const net = Network.get_default()
  const item = indicator(bar, "network", "network-offline-symbolic")
  const widget = button(item.box, () => run("kitty", "-e", "nmtui"))
  let disconnect = () => {}
  function update() {
    const wifi = net.primary === Network.Primary.WIFI ? net.wifi : null
    const wired = net.primary === Network.Primary.WIRED ? net.wired : null
    item.icon.icon_name = wifi?.icon_name || wired?.icon_name || "network-offline-symbolic"
    item.text(wifi?.ssid ? `${wifi.strength}%` : "")
    widget.tooltip_text = wifi?.ssid ? `Wi-Fi: ${wifi.ssid}` : wired ? "Wired network" : "Network disconnected"
  }
  function watchDevices() {
    disconnect()
    const wifi = net.wifi
    const wired = net.wired
    const wifiSignal = wifi?.connect("notify", update)
    const wiredSignal = wired?.connect("notify::icon-name", update)
    disconnect = () => {
      if (wifiSignal) wifi?.disconnect(wifiSignal)
      if (wiredSignal) wired?.disconnect(wiredSignal)
    }
    update()
  }
  const wifiSignal = net.connect("notify::wifi", watchDevices)
  const wiredSignal = net.connect("notify::wired", watchDevices)
  const primarySignal = net.connect("notify::primary", update)
  bar.cleanup.push(() => {
    net.disconnect(wifiSignal)
    net.disconnect(wiredSignal)
    net.disconnect(primarySignal)
    disconnect()
  })
  watchDevices()
  return widget
}

function sound(bar: BarContext) {
  const speaker = Wp.get_default().default_speaker
  const item = indicator(bar, "sound", "audio-volume-muted-symbolic")
  const widget = button(item.box, () => { speaker.mute = !speaker.mute })
  const rightClick = new Gtk.GestureClick({ button: 3 })
  rightClick.connect("released", () => run("pavucontrol", "--tab=3"))
  widget.add_controller(rightClick)
  scroll(widget, (step) => { speaker.volume = clamp(speaker.volume + step) })
  function update() {
    widget.sensitive = !!speaker.id
    item.icon.icon_name = speaker.volume_icon || "audio-volume-muted-symbolic"
    item.text(widget.sensitive ? `${percent(speaker.volume)}%` : "")
    widget.tooltip_text = `${speaker.description || "Sound"} · Click to mute · Scroll to adjust · Right-click for settings`
  }
  const id = speaker.connect("notify", update)
  bar.cleanup.push(() => speaker.disconnect(id))
  update()
  return widget
}

function brightness(bar: BarContext) {
  if (backlight === "") return null
  const devices = Brightness.get_default()
  const screen = backlight ? devices.backlights.get_device(backlight) : devices.screen
  if (!screen) return null
  const item = indicator(bar, "brightness", "display-brightness-symbolic")
  const widget = new Gtk.MenuButton({ child: item.box, css_classes: ["menu-control"], tooltip_text: "Screen brightness · Scroll to adjust" })
  const scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 5, 100, 1)
  scale.width_request = 180
  scale.draw_value = true
  const popover = new Gtk.Popover({ child: scale, position: bar.popoverPosition })
  widget.popover = popover
  let updating = false
  function update() {
    const value = percent(screen.brightness)
    item.text(`${value}%`)
    updating = true
    scale.set_value(value)
    updating = false
  }
  scale.connect("value-changed", () => {
    if (!updating) screen.brightness = scale.get_value() / 100
  })
  scroll(widget, (step) => { screen.brightness = clamp(screen.brightness + step, 0.05) })
  const id = screen.connect("notify::brightness", update)
  bar.cleanup.push(() => screen.disconnect(id))
  update()
  return widget
}

function battery(bar: BarContext) {
  const power = Battery.get_default()
  const item = indicator(bar, "battery", "battery-missing-symbolic")
  item.box.visible = false
  if (!power) return item.box
  function update() {
    const level = percent(power.percentage)
    const state = power.state
    const charging = state === Battery.State.CHARGING
    const full = state === Battery.State.FULLY_CHARGED
    const iconLevel = Math.round(level / 10) * 10
    item.box.visible = power.is_present && power.is_battery
    item.icon.icon_name = full ? "battery-level-100-charged-symbolic"
      : `battery-level-${iconLevel}${charging ? "-charging" : ""}-symbolic`
    item.text(`${level}%`)
    item.box.tooltip_text = charging ? "Battery charging" : full ? "Battery fully charged" : "Battery level"
    if (!charging && level <= 15) item.box.add_css_class("critical")
    else item.box.remove_css_class("critical")
  }
  const id = power.connect("notify", update)
  bar.cleanup.push(() => power.disconnect(id))
  update()
  return item.box
}

function dateTime(bar: BarContext) {
  const date = indicator(bar, "date", "x-office-calendar-symbolic")
  const time = indicator(bar, "clock", "preferences-system-time-symbolic")
  const dateFormat = bar.orientation === Gtk.Orientation.VERTICAL ? "%a\n%b %d" : "%a %b %d"
  const calendar = new Gtk.Calendar()
  const menu = new Gtk.MenuButton({
    child: date.box,
    popover: new Gtk.Popover({ child: calendar, position: bar.popoverPosition }),
    css_classes: ["menu-control"],
    tooltip_text: "Open calendar",
  })
  function update() {
    const now = GLib.DateTime.new_now_local()
    date.text(now.format(dateFormat) ?? "")
    time.text(now.format("%H:%M") ?? "")
  }
  // Reopen the calendar on the current day, even after the bar runs overnight.
  menu.popover?.connect("show", () => calendar.select_day(GLib.DateTime.new_now_local()))
  update()
  const timer = interval(1000, update)
  bar.cleanup.push(() => timer.cancel())
  return [menu, time.box] as const
}

function buildBar(monitor: Gdk.Monitor, vertical: boolean) {
  const bar: BarContext = {
    orientation: vertical ? Gtk.Orientation.VERTICAL : Gtk.Orientation.HORIZONTAL,
    popoverPosition: vertical ? Gtk.PositionType.RIGHT : Gtk.PositionType.BOTTOM,
    cleanup: [],
  }
  const anchor = Astal.WindowAnchor
  const window = new Astal.Window({
    application: app,
    name: "catppuccin-bar",
    namespace: "catppuccin-bar",
    gdkmonitor: monitor,
    anchor: anchor.TOP | anchor.LEFT | (vertical ? anchor.BOTTOM : anchor.RIGHT),
    layer: Astal.Layer.TOP,
    exclusivity: Astal.Exclusivity.EXCLUSIVE,
  })
  window.add_css_class("catppuccin-bar")
  const layout = new Gtk.CenterBox({
    orientation: bar.orientation,
    css_classes: ["bar", vertical ? "sidebar" : "topbar"],
    ...(vertical ? { width_request: 68 } : { height_request: 42 }),
  })
  layout.set_start_widget(workspaceSwitcher(monitor.get_connector(), bar))
  const status = new Gtk.Box({ orientation: bar.orientation, spacing: 8 })
  const light = brightness(bar)
  const [date, clock] = dateTime(bar)
  status.append(capsule(bar, bluetoothStatus(bar), networkStatus(bar)))
  status.append(capsule(bar, sound(bar), ...(light ? [light] : []), battery(bar), date, clock))
  layout.set_end_widget(status)
  window.set_child(layout)
  window.present()

  return () => {
    for (const dispose of bar.cleanup) dispose()
    window.destroy()
  }
}

function watchMonitor(monitor: Gdk.Monitor) {
  let vertical: boolean | undefined
  let dispose: (() => void) | undefined
  function syncGeometry() {
    const { width, height } = monitor.get_geometry()
    if (height <= 0 || width <= 0) return
    const nextVertical = width / height >= ultrawideAspectRatio
    if (nextVertical === vertical) return
    dispose?.()
    vertical = nextVertical
    dispose = buildBar(monitor, vertical)
  }
  const id = monitor.connect("notify::geometry", syncGeometry)
  syncGeometry()
  return () => {
    monitor.disconnect(id)
    dispose?.()
  }
}

function startBars() {
  const bars = new Map<Gdk.Monitor, () => void>()
  function syncMonitors() {
    const monitors = new Set(app.get_monitors())
    for (const [monitor, dispose] of bars) {
      if (monitors.has(monitor)) continue
      bars.delete(monitor)
      dispose()
    }
    for (const monitor of monitors) {
      if (!bars.has(monitor)) bars.set(monitor, watchMonitor(monitor))
    }
  }
  const id = app.connect("notify::monitors", syncMonitors)
  app.connect("shutdown", () => {
    app.disconnect(id)
    for (const dispose of bars.values()) dispose()
    bars.clear()
  })
  syncMonitors()
}

app.start({ instanceName: "catppuccin-bar", css: `${Object.hasOwn(palettes, flavor) ? palettes[flavor] : mocha}\n${style}`, main: startBars })
