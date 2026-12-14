import AVFoundation
// AVFoundation comparison for the same local file. No GPUI or forced activation.
import AppKit

func mark(_ name: String) {
  FileHandle.standardError.write(Data("\(name) \(Date().timeIntervalSince1970)\n".utf8))
}
mark("main")
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let window = NSWindow(
  contentRect: NSRect(x: 0, y: 0, width: 960, height: 540),
  styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
window.center()
mark("open")
let item = AVPlayerItem(url: URL(fileURLWithPath: CommandLine.arguments[1]))
let player = AVPlayer(playerItem: item)
player.isMuted = true
let layer = AVPlayerLayer(player: player)
window.contentView!.wantsLayer = true
window.contentView!.layer = layer
mark("opened")
window.makeKeyAndOrderFront(nil)
player.play()
var ready = false
var clockStarted = false
var displayed = false
var previous = Date()
var visible: Bool?
let timer = Timer.scheduledTimer(withTimeInterval: 0.02, repeats: true) { _ in
  let now = Date()
  let gap = now.timeIntervalSince(previous)
  if gap > 0.045 { FileHandle.standardError.write(Data("gap \(Int(gap * 1000))\n".utf8)) }
  previous = now
  let showing = window.occlusionState.contains(.visible)
  if showing != visible {
    mark(showing ? "visible" : "occluded")
    visible = showing
  }
  if !ready && item.status == .readyToPlay {
    mark("ready")
    ready = true
  }
  if !clockStarted && player.currentTime().seconds > 0 {
    mark("clock")
    clockStarted = true
  }
  if !displayed && layer.isReadyForDisplay {
    mark("layer")
    displayed = true
  }
}
app.run()
