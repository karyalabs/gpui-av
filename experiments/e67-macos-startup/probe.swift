// Sample the test window only. Never activate an app or interact with dialogs.
import Cocoa
import ScreenCaptureKit

func now() -> Double { Date().timeIntervalSince1970 }
func mark(_ key: String) { print(key, now()) }

final class Probe: NSObject, SCStreamOutput {
  var seen = false
  func stream(
    _ stream: SCStream, didOutputSampleBuffer b: CMSampleBuffer,
    of type: SCStreamOutputType
  ) {
    guard !seen, let v = b.imageBuffer else { return }
    CVPixelBufferLockBaseAddress(v, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(v, .readOnly) }
    let w = CVPixelBufferGetWidth(v)
    let h = CVPixelBufferGetHeight(v)
    let row = CVPixelBufferGetBytesPerRow(v)
    let p = CVPixelBufferGetBaseAddress(v)!.assumingMemoryBound(to: UInt8.self)
    var sum = 0
    for y in stride(from: h / 4, to: h * 3 / 4, by: 8) {
      for x in stride(from: w / 4, to: w * 3 / 4, by: 8) { sum += Int(p[y * row + x * 4 + 1]) }
    }
    if sum > 5000 {
      seen = true
      let delay =
        CMClockGetTime(CMClockGetHostTimeClock()).seconds - b.presentationTimeStamp.seconds
      print("picture", now() - delay)
    }
  }
}

let args = CommandLine.arguments
let mode = args[3]
let capture = args[4] == "capture"
_ = NSApplication.shared
let panel = NSPanel(
  contentRect: NSRect(x: 0, y: 0, width: 1240, height: 860),
  styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
panel.isOpaque = true
panel.backgroundColor = .darkGray
panel.level = .floating
panel.hidesOnDeactivate = false
let screen = NSScreen.screens[0].frame
panel.setFrameOrigin(NSPoint(x: screen.midX - 620, y: screen.midY - 430))
if mode == "covered" {
  panel.orderFrontRegardless()
  try await Task.sleep(for: .milliseconds(300))
}
let child = Process()
child.executableURL = URL(fileURLWithPath: args[1])
child.arguments = [args[2]]
let output = Probe()
var stream: SCStream?
var clicked = false
var prior = ""
var revealed = false
let base = now()
print("launch", base)
try child.run()
let pid = child.processIdentifier
let duration = mode == "covered" ? 8.0 : 2.5
var lastModalCheck = 0.0
while child.isRunning && now() - base < duration {
  try await Task.sleep(for: .milliseconds(25))
  if mode == "covered" && !revealed && now() - base >= 6 {
    panel.orderOut(nil)
    mark("reveal")
    revealed = true
  }
  let front = NSWorkspace.shared.frontmostApplication?.processIdentifier
  if let front, now() - lastModalCheck > 0.20 {
    lastModalCheck = now()
    let ax = AXUIElementCreateApplication(front)
    AXUIElementSetMessagingTimeout(ax, 0.05)
    var win: CFTypeRef?
    var modal: CFTypeRef?
    if AXUIElementCopyAttributeValue(ax, kAXFocusedWindowAttribute as CFString, &win) == .success,
      let win,
      AXUIElementCopyAttributeValue(win as! AXUIElement, kAXModalAttribute as CFString, &modal)
        == .success
    {
      if modal as? Bool == true { mark("modal") }
    } else {
      mark("ax_unknown")
    }
  }
  let list =
    CGWindowListCopyWindowInfo(
      [.optionOnScreenOnly, .excludeDesktopElements],
      kCGNullWindowID) as! [[String: Any]]
  guard
    let i = list.firstIndex(where: {
      $0["kCGWindowOwnerPID"] as? Int32 == pid && $0["kCGWindowLayer"] as? Int == 0
    })
  else { continue }
  let r = CGRect(dictionaryRepresentation: list[i]["kCGWindowBounds"] as! CFDictionary)!
  let above = list.prefix(i).map {
    CGRect(dictionaryRepresentation: $0["kCGWindowBounds"] as! CFDictionary)!
  }
  let state =
    above.contains(where: { $0.contains(r) })
    ? "covered" : (front == pid ? "focused" : "background")
  if state != prior {
    mark(state)
    prior = state
  }
  if mode == "covered" && !revealed && state != "covered" { panel.orderFrontRegardless() }
  if mode == "focus" && !clicked && front != pid && r.width > 900 {
    let point = CGPoint(x: r.midX, y: r.minY + 16)
    if !above.contains(where: { $0.contains(point) }) {
      for kind in [CGEventType.leftMouseDown, .leftMouseUp] {
        CGEvent(
          mouseEventSource: nil, mouseType: kind, mouseCursorPosition: point,
          mouseButton: .left)?.post(tap: .cghidEventTap)
      }
      clicked = true
      mark("click")
    }
  }
  if capture && stream == nil {
    let c = try await SCShareableContent.current
    guard
      let w = c.windows.first(where: {
        $0.owningApplication?.processID == pid && $0.frame.width > 500 && $0.frame.height > 300
      })
    else { continue }
    let cfg = SCStreamConfiguration()
    cfg.width = 480
    cfg.height = 270
    cfg.minimumFrameInterval = CMTime(value: 1, timescale: 60)
    cfg.showsCursor = false
    cfg.pixelFormat = kCVPixelFormatType_32BGRA
    let s = SCStream(
      filter: SCContentFilter(desktopIndependentWindow: w), configuration: cfg, delegate: nil)
    try s.addStreamOutput(output, type: .screen, sampleHandlerQueue: DispatchQueue(label: "pixels"))
    s.startCapture(completionHandler: { error in mark(error == nil ? "capture" : "capture_error") })
    stream = s
  }
}
stream?.stopCapture(completionHandler: nil)
if child.isRunning { child.terminate() }
child.waitUntilExit()
mark("stop")
