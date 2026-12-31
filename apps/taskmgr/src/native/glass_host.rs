//! Premultiplied alpha drawing for independent Clear glass or system Acrylic.
//! No desktop readback or additional render thread.
use super::{Handle, Rect, Point, Font, BitmapInfo, BitmapHeader, draw_text_raw, fill_raw, polyline_raw};
use rwin_ui::{Color,ThemeMode};
use rwin_ui::glass::{GlassFrame, premultiplied, over};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;

#[repr(C)]
struct Margins { left:i32,right:i32,top:i32,bottom:i32 }
#[repr(C)]
struct HighContrast { size:u32, flags:u32, scheme:*mut u16 }
#[repr(C)]
struct BlendFunction { operation:u8, flags:u8, constant_alpha:u8, alpha_format:u8 }

#[link(name="dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd:Handle,attr:u32,value:*const c_void,size:u32)->i32;
    fn DwmExtendFrameIntoClientArea(hwnd:Handle,margins:*const Margins)->i32;
    fn DwmIsCompositionEnabled(enabled:*mut i32)->i32;
}
#[link(name="user32")]
unsafe extern "system" {
    fn DrawIconEx(dc:Handle,x:i32,y:i32,icon:Handle,w:i32,h:i32,step:u32,brush:Handle,flags:u32)->i32;
    fn SystemParametersInfoW(action:u32,param:u32,value:*mut c_void,flags:u32)->i32;
    fn GetWindowLongPtrW(hwnd:Handle,index:i32)->isize;
    fn SetWindowLongPtrW(hwnd:Handle,index:i32,value:isize)->isize;
    fn UpdateLayeredWindow(hwnd:Handle,dst:Handle,position:*const Point,size:*const Point,src:Handle,origin:*const Point,key:u32,blend:*const BlendFunction,flags:u32)->i32;
}
#[link(name="gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc:Handle)->Handle;
    fn DeleteDC(dc:Handle)->i32;
    fn CreateDIBSection(dc:Handle,info:*const BitmapInfo,usage:u32,bits:*mut *mut c_void,section:Handle,offset:u32)->Handle;
    fn SelectObject(dc:Handle,object:Handle)->Handle;
    fn DeleteObject(object:Handle)->i32;
    fn GdiFlush()->i32;
    fn BitBlt(dst:Handle,x:i32,y:i32,w:i32,h:i32,src:Handle,sx:i32,sy:i32,rop:u32)->i32;
}

#[link(name="msimg32")]
unsafe extern "system" {
    fn AlphaBlend(dst:Handle,x:i32,y:i32,w:i32,h:i32,src:Handle,sx:i32,sy:i32,sw:i32,sh:i32,blend:BlendFunction)->i32;
}
/// Rasterize on black and white to recover premultiplied icon alpha,
/// including legacy AND/XOR-mask icons. No GDI handles cross threads.
pub(super) fn raster_icon(icon:Handle)->Option<[u32;256]> {
    let mut dib=Dib::new(16,16)?;
    let mut black=[0u32;256];
    dib.pixels_mut().fill(0);
    // SAFETY: owned DIB/DC, valid icon retained by caller; flush before CPU access.
    if unsafe{DrawIconEx(dib.dc,0,0,icon,16,16,0,null_mut(),3)}==0{return None;}
    // SAFETY: sync GDI output.
    unsafe{GdiFlush();}
    black.copy_from_slice(dib.pixels());
    dib.pixels_mut().fill(0x00ffffff);
    // SAFETY: same DIB and icon, white background for coverage.
    if unsafe{DrawIconEx(dib.dc,0,0,icon,16,16,0,null_mut(),3)}==0{return None;}
    // SAFETY: sync GDI output before reading.
    unsafe{GdiFlush();}
    for (b,&w) in black.iter_mut().zip(dib.pixels()) {
        let difference=[0,8,16].into_iter().map(|shift|((w>>shift)&255).saturating_sub((*b>>shift)&255)).max().unwrap_or(255);
        let a=255-difference;
        *b=(a<<24)|(((*b>>16)&255).min(a)<<16)|(((*b>>8)&255).min(a)<<8)|(*b&255).min(a);
    }
    Some(black)
}

/// Change only the current window's extended style, never OS settings.
pub(super) fn set_layered(hwnd:Handle,enabled:bool)->bool {
    const LAYERED:isize=0x00080000;
    // SAFETY: HWND belongs to the UI thread; GWL_EXSTYLE returns its flags.
    unsafe {
        let old=GetWindowLongPtrW(hwnd,-20);
        let new=if enabled {old|LAYERED} else {old&!LAYERED};
        if new!=old {SetWindowLongPtrW(hwnd,-20,new);}
        (GetWindowLongPtrW(hwnd,-20)&LAYERED!=0)==enabled
    }
}

fn attribute(hwnd:Handle,id:u32,value:u32)->bool {
    // SAFETY: HWND belongs to the caller's UI thread; DWM reads exactly one DWORD.
    unsafe { DwmSetWindowAttribute(hwnd,id,(&value as *const u32).cast(),size_of::<u32>() as u32)>=0 }
}

/// Returns true only if the compositor accepted the real Acrylic material
/// and full-window extension. A successful request is not proof of actual blur:
/// Windows may replace Acrylic with its solid fallback according to policy.
pub(super) fn configure(hwnd:Handle, mode:ThemeMode, requested:bool)->bool {
    const DWMWA_USE_IMMERSIVE_DARK_MODE:u32=20;
    const DWMWA_WINDOW_CORNER_PREFERENCE:u32=33;
    const DWMWA_SYSTEMBACKDROP_TYPE:u32=38;
    const DWMSBT_NONE:u32=1;
    const DWMSBT_TRANSIENTWINDOW:u32=3;
    let _=attribute(hwnd,DWMWA_USE_IMMERSIVE_DARK_MODE,u32::from(mode==ThemeMode::Dark));
    let _=attribute(hwnd,DWMWA_WINDOW_CORNER_PREFERENCE,2);
    let mut hc=HighContrast{size:size_of::<HighContrast>() as u32,flags:0,scheme:null_mut()};
    let mut enabled=0_i32;
    // SAFETY: correctly sized HIGHCONTRASTW and BOOL outputs; read-only queries.
    let available=unsafe {
        DwmIsCompositionEnabled(&mut enabled)>=0 && enabled!=0 &&
        SystemParametersInfoW(0x0042,hc.size,(&mut hc as *mut HighContrast).cast(),0)!=0 && hc.flags&1==0
    };
    if requested && available && attribute(hwnd,DWMWA_SYSTEMBACKDROP_TYPE,DWMSBT_TRANSIENTWINDOW) {
        let margins=Margins{left:-1,right:-1,top:-1,bottom:-1};
        // SAFETY: live HWND and initialized MARGINS for full-window extension.
        if unsafe {DwmExtendFrameIntoClientArea(hwnd,&margins)>=0} {return true;}
    }
    let _=attribute(hwnd,DWMWA_SYSTEMBACKDROP_TYPE,DWMSBT_NONE);
    let margins=Margins{left:0,right:0,top:0,bottom:0};
    // SAFETY: reset the same window's extended client frame; no global changes.
    unsafe {DwmExtendFrameIntoClientArea(hwnd,&margins);}
    false
}

const STRIPE_HEIGHT:i32=128;
const MASK_HEIGHT:i32=64;
const MAX_WIDTH:i32=4096;

struct Dib {
    dc:Handle, bitmap:Handle, old:Handle, bits:*mut u32, width:i32, height:i32,
}
impl Dib {
    fn new(width:i32,height:i32)->Option<Self> {
        if width<=0 || width>MAX_WIDTH || height<=0 || i64::from(width)*i64::from(height)>4_194_304 {return None;}
        let info=BitmapInfo{header:BitmapHeader{size:size_of::<BitmapHeader>() as u32,width,height:-height,
            planes:1,bit_count:32,compression:0,size_image:0,xppm:0,yppm:0,colors_used:0,colors_important:0},colors:[0]};
        let mut bits=null_mut();
        // SAFETY: compatible memory DC with correctly initialized top-down 32-bit
        // BI_RGB header; the returned storage belongs to the created bitmap.
        let (dc,bitmap)=unsafe {
            let dc=CreateCompatibleDC(null_mut());
            if dc.is_null() {return None;}
            let bitmap=CreateDIBSection(dc,&info,0,&mut bits,null_mut(),0);
            (dc,bitmap)
        };
        if bitmap.is_null() || bits.is_null() {
            // SAFETY: handles are owned here and have not been selected.
            unsafe {if !bitmap.is_null(){DeleteObject(bitmap);} DeleteDC(dc);}
            return None;
        }
        // SAFETY: owned memory DC and DIB selected exactly once.
        let old=unsafe {SelectObject(dc,bitmap)};
        if old.is_null() || old as isize == -1 {
            // SAFETY: unsuccessful selection leaves both objects independently owned.
            unsafe {DeleteObject(bitmap);DeleteDC(dc);}
            return None;
        }
        Some(Self{dc,bitmap,old,bits:bits.cast(),width,height})
    }
    fn pixels_mut(&mut self)->&mut [u32] {
        // SAFETY: length equals the DIB allocation; callers flush GDI before CPU access.
        unsafe {std::slice::from_raw_parts_mut(self.bits,(self.width*self.height) as usize)}
    }
    fn pixels(&self)->&[u32] {
        // SAFETY: allocation is live, GDI has completed drawing before reads.
        unsafe {std::slice::from_raw_parts(self.bits,(self.width*self.height) as usize)}
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: restore the DC's original bitmap before releasing both owned objects.
        unsafe {GdiFlush();SelectObject(self.dc,self.old);DeleteObject(self.bitmap);DeleteDC(self.dc);}
    }
}

/// A reusable 128-row surface + 64-row glyph mask; memory is bounded by
/// width, not desktop height. The compositor gets premultiplied BGRA via BitBlt.
pub(super) struct Surface {
    stripe:Dib, mask:Dib, y:i32, rows:i32, xmap:Vec<usize>, source_width:u32,
}
impl Surface {
    pub(super) fn new(width:i32)->Option<Self> {Self::with_height(width,STRIPE_HEIGHT)}
    pub(super) fn with_height(width:i32,height:i32)->Option<Self> {
        Some(Self{stripe:Dib::new(width,height)?,mask:Dib::new(width,MASK_HEIGHT)?,
            y:0,rows:0,xmap:Vec::new(),source_width:0})
    }
    pub(super) fn width(&self)->i32 {self.stripe.width}
    pub(super) fn height(&self)->i32 {self.stripe.height}
    pub(super) fn step()->i32 {STRIPE_HEIGHT}
    pub(super) fn prepare(&mut self,frame:&GlassFrame,y:i32,height:i32) {
        self.y=y;self.rows=(height-y).clamp(0,self.stripe.height);
        let width=self.width() as usize;
        if self.source_width!=frame.width {
            self.xmap=(0..width).map(|x|x*frame.width as usize/width).collect();
            self.source_width=frame.width;
        }
        // SAFETY: ensure the preceding BitBlt reading this DIB has completed.
        unsafe {GdiFlush();}
        let out=self.stripe.pixels_mut();
        for row in 0..self.rows as usize {
            let src_y=(y as usize+row)*frame.height as usize/height as usize;
            let source=&frame.pixels[src_y*frame.width as usize..(src_y+1)*frame.width as usize];
            for (dst,&x) in out[row*width..(row+1)*width].iter_mut().zip(&self.xmap) {*dst=source[x];}
        }
    }
    pub(super) fn present(&self,dc:Handle)->bool {
        // SAFETY: live window paint DC, live selected BGRA DIB, and valid rectangle.
        unsafe {BitBlt(dc,0,self.y,self.width(),self.rows,self.stripe.dc,0,0,0x00cc0020)!=0}
    }
    pub(super) fn present_clear(&self,hwnd:Handle)->bool {
        let size=Point{x:self.width(),y:self.height()};
        let origin=Point{x:0,y:0};
        let blend=BlendFunction{operation:0,flags:0,constant_alpha:255,alpha_format:1};
        // SAFETY: full-window premultiplied 32-bit DIB, size and source origin
        // remain valid throughout the call; null destination keeps position.
        unsafe {GdiFlush();UpdateLayeredWindow(hwnd,null_mut(),std::ptr::null(),&size,self.stripe.dc,&origin,0,&blend,2)!=0}
    }
    fn intersects(&self,r:Rect)->bool {
        r.right>0 && r.left<self.width() && r.bottom>self.y && r.top<self.y+self.rows
            && r.right>r.left && r.bottom>r.top
    }
    fn text(&mut self,r:Rect,value:&str,font:&Font,color:Color,align:u32) {
        if !self.intersects(r) || value.is_empty(){return;}
        let w=(r.right-r.left).min(self.mask.width);
        let h=(r.bottom-r.top).min(MASK_HEIGHT);
        if w<=0 || h<=0 {return;}
        let mw=self.mask.width as usize;
        // SAFETY: ensure previous GDI text drawing completed before zeroing the mask.
        unsafe {GdiFlush();}
        let pixels=self.mask.pixels_mut();
        for row in 0..h as usize {pixels[row*mw..row*mw+w as usize].fill(0);}
        // Grayscale GDI coverage from white glyphs on black. Color and alpha
        // are composited explicitly rather than trusting GDI's alpha bytes.
        draw_text_raw(self.mask.dc,Rect::new(0,0,w,h),value,font,Color(255,255,255),align);
        // SAFETY: sync GDI access to the glyph-mask DIB before reading its pixels.
        unsafe {GdiFlush();}
        let x0=r.left.max(0);
        let x1=(r.left+w).min(self.width());
        let y0=r.top.max(self.y);
        let y1=(r.top+h).min(self.y+self.rows);
        let sw=self.width() as usize;
        let mask=self.mask.pixels();
        let dst=self.stripe.pixels_mut();
        for y in y0..y1 {
            let mi=(y-r.top) as usize*mw;
            let di=(y-self.y) as usize*sw;
            for x in x0..x1 {
                let b=mask[mi+(x-r.left) as usize];
                let a=(b&255).max((b>>8)&255).max((b>>16)&255) as u8;
                if a!=0 {let i=di+x as usize;dst[i]=over(dst[i],premultiplied(color,a));}
            }
        }
    }
    fn fill(&mut self,r:Rect,color:Color) {
        if !self.intersects(r){return;}
        let w=self.width() as usize;
        let (x0,x1)=(r.left.max(0) as usize,r.right.min(self.width()) as usize);
        let (y0,y1)=((r.top.max(self.y)-self.y) as usize,(r.bottom.min(self.y+self.rows)-self.y) as usize);
        let pix=premultiplied(color,255);
        let dst=self.stripe.pixels_mut();
        for y in y0..y1 {dst[y*w+x0..y*w+x1].fill(pix);}
    }
    fn polyline(&mut self,points:&[Point],color:Color) {
        let w=self.width();
        let (top,bottom)=(self.y,self.y+self.rows);
        let pix=premultiplied(color,255);
        let dst=self.stripe.pixels_mut();
        for segment in points.windows(2) {
            let (mut x,mut y)=(segment[0].x,segment[0].y);
            let (x1,y1)=(segment[1].x,segment[1].y);
            if y.min(y1)>=bottom || y.max(y1)<top {continue;}
            let dx=(x1-x).abs();let dy=-(y1-y).abs();
            let sx=(x1-x).signum();let sy=(y1-y).signum();
            let mut error=dx+dy;
            loop {
                if (0..w).contains(&x) && (top..bottom).contains(&y) {
                    dst[(y-top) as usize*w as usize+x as usize]=pix;
                }
                if x==x1 && y==y1 {break;}
                let e2=2*error;
                if e2>=dy {error+=dy;x+=sx;}
                if e2<=dx {error+=dx;y+=sy;}
            }
        }
    }
}

pub(super) enum Canvas<'a> { Opaque(Handle), Acrylic(&'a mut Surface) }
impl Canvas<'_> {
    pub(super) fn text(&mut self,r:Rect,value:&str,font:&Font,color:Color,align:u32) {
        match self {Self::Opaque(dc)=>draw_text_raw(*dc,r,value,font,color,align),
            Self::Acrylic(s)=>s.text(r,value,font,color,align)}
    }
    pub(super) fn fill(&mut self,r:Rect,color:Color) {
        match self {Self::Opaque(dc)=>fill_raw(*dc,r,color),Self::Acrylic(s)=>s.fill(r,color)}
    }
    pub(super) fn polyline(&mut self,points:&[Point],color:Color) {
        match self {Self::Opaque(dc)=>polyline_raw(*dc,points,color),Self::Acrylic(s)=>s.polyline(points,color)}
    }
    pub(super) fn icon(&mut self,x:i32,y:i32,pixels:&[u32;256]) {
        match self {
            Self::Opaque(dc)=>{
                if let Some(mut dib)=Dib::new(16,16) {
                    dib.pixels_mut().copy_from_slice(pixels);
                    // SAFETY: source bitmap remains alive through AlphaBlend and GDI flush on drop.
                    unsafe {AlphaBlend(*dc,x,y,16,16,dib.dc,0,0,16,16,BlendFunction{operation:0,flags:0,constant_alpha:255,alpha_format:1});}
                }
            }
            Self::Acrylic(s)=>{
                let w=s.width() as usize;let top=s.y;let bottom=top+s.rows;
                let dst=s.stripe.pixels_mut();
                for dy in 0..16 {for dx in 0..16 {
                    let (px,py)=(x+dx,y+dy);
                    if (0..w as i32).contains(&px) && (top..bottom).contains(&py){
                        let i=(py-top) as usize*w+px as usize;
                        dst[i]=over(dst[i],pixels[(dy*16+dx) as usize]);
                    }
                }}
            }
        }
    }
    pub(super) fn intersects(&self,r:Rect)->bool {
        match self {Self::Opaque(_)=>true,Self::Acrylic(s)=>s.intersects(r)}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_preserves_alpha_and_glyph_foreground() {
        let mut s=Surface::new(160).expect("native DIB allocation");
        let p=premultiplied(Color(24,56,80),40);
        let frame=GlassFrame{width:1,height:1,pixels:vec![p]};
        s.prepare(&frame,0,100);
        let font=Font::new(18,600);
        s.text(Rect::new(4,4,150,30),"RWin",&font,Color(255,255,255),0);
        let mut dest=Dib::new(160,128).expect("destination DIB");
        dest.pixels_mut().fill(0);
        assert!(s.present(dest.dc));
        // SAFETY: wait until the bitmap-to-bitmap BitBlt has completed.
        unsafe {GdiFlush();}
        let out=dest.pixels();
        assert_eq!(out[99*160+159],p);
        assert!(out[..160*30].iter().any(|&v|v>>24>180));
        assert!(out[..160*30].iter().all(|&v| {
            let a=v>>24;((v>>16)&255)<=a && ((v>>8)&255)<=a && (v&255)<=a
        }));
    }
}
