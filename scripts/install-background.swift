// Draws assets/install-background.png, the disk image window's background: swift scripts/install-background.swift
// Icon positions are set in package.sh and must match.
import AppKit
let W=660.0,H=440.0,s=2.0
func rgb(_ h:Int,_ a:Double=1)->NSColor{NSColor(srgbRed:Double(h>>16&255)/255,green:Double(h>>8&255)/255,blue:Double(h&255)/255,alpha:a)}
let cols=[0xFF9F0A,0xFF453A,0x64D2FF,0x30D158]
func render(_ w:Double,_ h:Double,_ out:String,_ f:()->Void){
 let r=NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:Int(w*s),pixelsHigh:Int(h*s),bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
 r.size=NSSize(width:w,height:h);NSGraphicsContext.current=NSGraphicsContext(bitmapImageRep:r);f()
 try! r.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:out))}
func text(_ t:String,_ x:Double,_ y:Double,_ z:Double,_ c:NSColor,_ w:NSFont.Weight = .regular){
 let a=NSAttributedString(string:t,attributes:[.font:NSFont.systemFont(ofSize:z,weight:w),.foregroundColor:c]);a.draw(at:NSPoint(x:x-a.size().width/2,y:y))}
func rr(_ x:Double,_ y:Double,_ w:Double,_ h:Double,_ r:Double)->NSBezierPath{NSBezierPath(roundedRect:NSRect(x:x,y:y,width:w,height:h),xRadius:r,yRadius:r)}
func glow(_ x:Double,_ y:Double,_ r:Double,_ c:Int,_ a:Double){NSGradient(starting:rgb(c,a),ending:rgb(c,0))!.draw(fromCenter:NSPoint(x:x,y:y),radius:0,toCenter:NSPoint(x:x,y:y),radius:r,options:[])}
func background(){
 NSGradient(starting:rgb(0x26262E),ending:rgb(0x111114))!.draw(in:NSRect(x:0,y:0,width:W,height:H),angle:-90)
 glow(170,235,190,0xFF9F0A,0.13);glow(490,235,190,0x64D2FF,0.16)
 text("Install Beat Rack",W/2,H-72,28,rgb(0xF5F5F7),.bold)
 text("Drag the app onto your Applications folder",W/2,H-98,14,rgb(0xA1A1A8))
 // sequencer pads light up toward Applications
 for i in 0..<4{let x=264+Double(i)*28,c=cols[i]
  glow(x+10,235,26,c,0.35);rgb(c,0.45+0.18*Double(i)).setFill();rr(x,225,20,20,5).fill()}
 let p=NSBezierPath();p.lineWidth=5;p.lineCapStyle = .round;p.lineJoinStyle = .round
 p.move(to:NSPoint(x:382,y:247));p.line(to:NSPoint(x:394,y:235));p.line(to:NSPoint(x:382,y:223));rgb(0xF5F5F7).setStroke();p.stroke()
 // light plates: Finder draws labels in black over a background picture, even in dark mode
 for x in [170.0,490.0]{rgb(0xD6D6DC).setFill();rr(x-52,141,104,22,11).fill()}
 // a step grid fading out along the bottom
 let on:[Set<Int>]=[[0,4,8,12,16,20],[2,6,10,14,18,22],[0,3,6,8,11,14,16,19,22],[5,7,13,15,21,23]]
 for r in 0..<4{for i in 0..<24{let a=0.75-0.17*Double(r)
  (on[r].contains(i) ? rgb(cols[r],a*0.75):rgb(0xFFFFFF,a*0.09)).setFill()
  rr(18+Double(i)*26.2,74-Double(r)*21,21,15,3.5).fill()}}
}
render(W,H,"assets/install-background.png",background)
