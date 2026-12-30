//! Bounded optical glass: opaque scene fallback and premultiplied overlay
//! for the native desktop compositor. No desktop readback or render loop.
use crate::{Color, Quality, Theme, ThemeMode};

pub const MAX_WIDTH: u32 = 640;
pub const MAX_HEIGHT: u32 = 420;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Panel {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub radius: i32,
}

#[derive(Debug)]
pub struct GlassFrame {
    pub width: u32,
    pub height: u32,
    /// Top-down DIB pixels: 0x00RRGGBB in fallback, 0xAARRGGBB premultiplied in overlay.
    pub pixels: Vec<u32>,
}

fn pack(Color(r, g, b): Color) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}
/// Premultiplied, little-endian BGRA pixel used by the compositor.
pub fn premultiplied(Color(r,g,b): Color, a: u8) -> u32 {
    let a = u32::from(a);
    let mul = |v: u8| (u32::from(v)*a+127)/255;
    (a<<24)|(mul(r)<<16)|(mul(g)<<8)|mul(b)
}

/// Porter-Duff source-over for two premultiplied pixels.
pub fn over(dst: u32, src: u32) -> u32 {
    let inv = 255-(src>>24);
    let channel = |shift: u32| ((src>>shift)&255)+(((dst>>shift)&255)*inv+127)/255;
    (channel(24)<<24)|(channel(16)<<16)|(channel(8)<<8)|channel(0)
}

fn unpack(p: u32) -> Color {
    Color((p >> 16) as u8, (p >> 8) as u8, p as u8)
}
fn blend(a: Color, b: Color, weight: f32) -> Color {
    let w = weight.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * w).round() as u8;
    Color(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

// Separable sliding-sum box blur: each line is linear in its length.
fn blur(src: &[u32], w: usize, h: usize, r: usize) -> Vec<u32> {
    let pass = |input: &[u32], horizontal: bool| {
        let mut out = vec![0; input.len()];
        let (lines, len) = if horizontal { (h,w) } else { (w,h) };
        let index = |line: usize, pos: isize| {
            let pos = pos.clamp(0, len as isize-1) as usize;
            if horizontal { line*w+pos } else { pos*w+line }
        };
        let r = r as isize;
        let count = (2*r+1) as i32;
        let channels = |p| { let Color(a,b,c) = unpack(p); [i32::from(a), i32::from(b), i32::from(c)] };
        for line in 0..lines {
            let mut sum = [0;3];
            for k in -r..=r {
                let c = channels(input[index(line,k)]);
                for i in 0..3 { sum[i] += c[i]; }
            }
            for pos in 0..len as isize {
                out[index(line,pos)] = pack(Color((sum[0]/count) as u8,(sum[1]/count) as u8,(sum[2]/count) as u8));
                let remove = channels(input[index(line,pos-r)]);
                let add = channels(input[index(line,pos+r+1)]);
                for i in 0..3 { sum[i] += add[i]-remove[i]; }
            }
        }
        out
    };
    pass(&pass(src,true),false)
}

// Distance and outward unit normal of a rounded rectangle. The normal
// displaces scene samples on *all* four edges and around the curved corners.
fn lens_edge(p: Panel, x: f32, y: f32) -> (f32, f32, f32) {
    let hw = p.width as f32 * 0.5;
    let hh = p.height as f32 * 0.5;
    let r = (p.radius.max(0) as f32).min(hw).min(hh);
    let dx = x - (p.x as f32 + hw);
    let dy = y - (p.y as f32 + hh);
    let qx = dx.abs()-hw+r;
    let qy = dy.abs()-hh+r;
    let (ax,ay) = (qx.max(0.0),qy.max(0.0));
    let length = ax.hypot(ay);
    let distance = length+qx.max(qy).min(0.0)-r;
    let (nx,ny) = if length > 0.0 { (ax/length*dx.signum(),ay/length*dy.signum()) }
        else if qx > qy { (dx.signum(),0.0) } else { (0.0,dy.signum()) };
    (distance,nx,ny)
}

fn sample(src: &[u32], w: usize, h: usize, x: f32, y: f32) -> Color {
    let x = x.clamp(0.0, w as f32-1.0);
    let y = y.clamp(0.0, h as f32-1.0);
    let (ix,iy) = (x as usize,y as usize);
    let (jx,jy) = ((ix+1).min(w-1),(iy+1).min(h-1));
    let (fx,fy) = (x-ix as f32,y-iy as f32);
    blend(blend(unpack(src[iy*w+ix]),unpack(src[iy*w+jx]),fx),
        blend(unpack(src[jy*w+ix]),unpack(src[jy*w+jx]),fx),fy)
}

fn backdrop(theme: Theme, x: f32, y: f32) -> Color {
    if theme.quality == Quality::Solid { return theme.palette.background; }
    let (cool,warm,light) = match theme.mode {
        ThemeMode::Dark => (Color(20,65,84),Color(53,34,81),Color(59,95,115)),
        ThemeMode::Light => (Color(186,226,235),Color(217,215,240),Color(255,255,255)),
    };
    let glow = |cx: f32,cy: f32| (1.0-((x-cx).powi(2)+(y-cy).powi(2))*2.3).max(0.0);
    let base = blend(theme.palette.background,cool,glow(0.08,0.12)*0.90);
    let base = blend(base,warm,glow(0.92,0.87)*0.83);
    // Broad curved ribbons provide a scene for the lens to bend, rather
    // than a nearly uniform gradient on which refraction is invisible.
    let curve = y-(0.27+0.38*x+0.16*(x-0.5).powi(2));
    let ribbon = (1.0-curve.abs()/0.18).max(0.0);
    let second = (1.0-(curve-0.30).abs()/0.14).max(0.0);
    let base = blend(base,light,ribbon*ribbon*0.25);
    blend(base,warm,second*second*0.22)
}

impl GlassFrame {
    /// Own cold-blue glass over the documented system Acrylic backdrop.
    pub fn render_overlay(client_width:u32,client_height:u32,panels:&[Panel],theme:Theme)->Self {
        Self::render_material(client_width,client_height,panels,theme,false,false)
    }

    /// True per-pixel translucency. The desktop compositor blends underlying
    /// windows directly; this path does not claim to blur or refract them.
    pub fn render_clear(client_width:u32,client_height:u32,panels:&[Panel],theme:Theme,maximized:bool)->Self {
        Self::render_material(client_width,client_height,panels,theme,true,maximized)
    }

    fn render_material(client_width:u32,client_height:u32,panels:&[Panel],theme:Theme,clear:bool,maximized:bool)->Self {
        let (cw,ch)=(client_width.max(1),client_height.max(1));
        let scale=1.5_f32.max(cw as f32/MAX_WIDTH as f32).max(ch as f32/MAX_HEIGHT as f32);
        let width=((cw as f32/scale).ceil() as u32).clamp(1,MAX_WIDTH);
        let height=((ch as f32/scale).ceil() as u32).clamp(1,MAX_HEIGHT);
        let (w,h)=(width as usize,height as usize);
        let (sx,sy)=(cw as f32/w as f32,ch as f32/h as f32);
        let aa=sx.max(sy);
        let dark=theme.mode==ThemeMode::Dark;
        let high=theme.quality==Quality::High;
        let (top,bottom,pane,reflection)=if dark {
            (Color(35,65,88),Color(15,28,44),Color(49,83,110),Color(205,235,255))
        } else {
            (Color(221,240,250),Color(190,213,231),Color(246,252,255),Color(255,255,255))
        };
        let base_alpha=if theme.quality==Quality::Solid {255} else if clear {if high {184} else {205}} else if high {50} else {72};
        let pane_alpha=if high {24} else {36};
        let window=Panel{x:0,y:0,width:cw as i32,height:ch as i32,radius:if maximized {0} else {20}};
        let mut pixels=vec![0;w*h];
        for y in 0..h {
            for x in 0..w {
                let (cx,cy)=((x as f32+0.5)*sx,(y as f32+0.5)*sy);
                let v=cy/ch as f32;
                let glow=(1.0-cx/cw as f32)*0.12;
                let tint=blend(top,bottom,(v*0.82+0.08-glow).clamp(0.0,1.0));
                let (d,nx,ny)=lens_edge(window,cx,cy);
                let coverage=if clear && !maximized {(0.5-d/aa).clamp(0.0,1.0)} else {1.0};
                if coverage==0.0 {continue;}
                let mut pixel=premultiplied(tint,(base_alpha as f32*coverage) as u8);
                let rim=(1.0-d.abs()/(aa*1.35)).clamp(0.0,1.0);
                let facing=(-nx*0.55-ny*0.85).max(0.0);
                let shine=rim*(0.30+0.45*facing)*coverage;
                pixel=over(pixel,premultiplied(reflection,(shine*255.0) as u8));
                pixels[y*w+x]=pixel;
            }
        }
        for &p in panels {
            if p.width<=0 || p.height<=0 {continue;}
            let pad=aa+1.0;
            let x0=(((p.x as f32-pad)/sx).floor() as usize).min(w);
            let x1=(((p.x as f32+p.width as f32+pad)/sx).ceil() as usize).min(w);
            let y0=(((p.y as f32-pad)/sy).floor() as usize).min(h);
            let y1=(((p.y as f32+p.height as f32+pad)/sy).ceil() as usize).min(h);
            for y in y0..y1 {
                for x in x0..x1 {
                    let (cx,cy)=((x as f32+0.5)*sx,(y as f32+0.5)*sy);
                    let (d,nx,ny)=lens_edge(p,cx,cy);
                    let coverage=(0.5-d/aa).clamp(0.0,1.0);
                    if coverage==0.0 {continue;}
                    let i=y*w+x;
                    let facing=(-nx*0.48-ny*0.88).max(0.0);
                    let rim=(1.0-d.abs()/(aa*1.05)).clamp(0.0,1.0);
                    let pixel=over(pixels[i],premultiplied(pane,(pane_alpha as f32*coverage) as u8));
                    pixels[i]=over(pixel,premultiplied(reflection,(rim*(0.20+0.25*facing)*coverage*255.0) as u8));
                }
            }
        }
        Self{width,height,pixels}
    }

    pub fn render(client_width: u32, client_height: u32, panels: &[Panel], theme: Theme) -> Self {
        let cw = client_width.max(1);
        let ch = client_height.max(1);
        let scale = 1.5_f32.max(cw as f32/MAX_WIDTH as f32).max(ch as f32/MAX_HEIGHT as f32);
        let width = ((cw as f32/scale).ceil() as u32).clamp(1,MAX_WIDTH);
        let height = ((ch as f32/scale).ceil() as u32).clamp(1,MAX_HEIGHT);
        let (w,h) = (width as usize,height as usize);
        let (sx,sy) = (cw as f32/w as f32,ch as f32/h as f32);
        let aa = sx.max(sy);
        let mut scene = Vec::with_capacity(w*h);
        for y in 0..h {
            for x in 0..w {
                scene.push(pack(backdrop(theme,x as f32/w as f32,y as f32/h as f32)));
            }
        }
        let radius = if theme.material.blur_dp == 0 { 0 } else {
            (f32::from(theme.material.blur_dp)/(2.0*aa)).round().clamp(1.0,12.0) as usize
        };
        let blurred = (radius > 0).then(|| blur(&scene,w,h,radius));
        let mut pixels = scene;
        let high = theme.quality == Quality::High;
        let solid = theme.quality == Quality::Solid;
        let dark = theme.mode == ThemeMode::Dark;
        let shadow = if dark { Color(2,7,18) } else { Color(74,97,128) };
        let reflection = if dark { Color(210,240,255) } else { Color(255,255,255) };
        for &panel in panels {
            if panel.width <= 0 || panel.height <= 0 { continue; }
            let pad = 12.0+aa;
            let x0 = (((panel.x as f32-pad)/sx).floor() as usize).min(w);
            let x1 = (((panel.x as f32+panel.width as f32+pad)/sx).ceil() as usize).min(w);
            let y0 = (((panel.y as f32-pad)/sy).floor() as usize).min(h);
            let y1 = (((panel.y as f32+panel.height as f32+pad)/sy).ceil() as usize).min(h);
            for y in y0..y1 {
                let cy = (y as f32+0.5)*sy;
                for x in x0..x1 {
                    let cx = (x as f32+0.5)*sx;
                    let (distance,nx,ny) = lens_edge(panel,cx,cy);
                    let index = y*w+x;
                    let mut behind = unpack(pixels[index]);
                    // Narrow soft exterior shadow separates the glass from the scene.
                    if !solid && distance > 0.0 && distance < 10.0 {
                        let drop = 1.0-distance/10.0;
                        behind = blend(behind,shadow,drop*drop*(0.14+ny.max(0.0)*0.13));
                        pixels[index] = pack(behind);
                    }
                    let coverage = (0.5-distance/aa).clamp(0.0,1.0);
                    if coverage == 0.0 { continue; }
                    let depth = (-distance).max(0.0);
                    let glass = if solid {
                        blend(theme.palette.solid_surface,theme.palette.border,
                            (1.0-depth/aa.max(1.0)).max(0.0)*0.55)
                    } else {
                        let lens_width = if high { 18.0 } else { 12.0 };
                        let rim = (1.0-depth/lens_width).clamp(0.0,1.0);
                        let displacement = if theme.material.refraction_enabled {
                            rim*rim*if high { 20.0 } else { 10.0 }
                        } else { 0.0 };
                        let source = blurred.as_ref().map_or(behind,|b| sample(b,w,h,
                            x as f32-nx*displacement/sx,y as f32-ny*displacement/sy));
                        let tint = blend(source,theme.palette.solid_surface,theme.material.surface_opacity);
                        // A narrow bright Fresnel rim and a second inner lip,
                        // biased toward the upper-left light source.
                        let facing = (-nx*0.48-ny*0.88).clamp(-1.0,1.0);
                        let outer = (1.0-depth/(aa*1.35).max(2.2)).max(0.0);
                        let lip = (1.0-(depth-4.2).abs()/3.0).max(0.0);
                        let top = (1.0-(cy-panel.y as f32)/panel.height as f32).clamp(0.0,1.0);
                        let shaded = blend(tint,shadow,rim*0.15*(1.0-facing.max(0.0)));
                        let sheen = blend(shaded,reflection,top.powi(3)*theme.material.highlight_opacity*0.10);
                        let sheen = blend(sheen,reflection,outer*theme.material.highlight_opacity*(0.55+facing.max(0.0)*0.75));
                        blend(sheen,reflection,lip*theme.material.highlight_opacity*(0.12+facing.max(0.0)*0.20))
                    };
                    pixels[index] = pack(blend(behind,glass,coverage));
                }
            }
        }
        Self {width,height,pixels}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Motion;
    fn theme(q: Quality) -> Theme { Theme::new(ThemeMode::Dark,q,Motion::Reduced) }
    #[test]
    fn alpha_composition_preserves_transparency_and_opaque_foreground() {
        let color=Color(240,120,60);
        let translucent=premultiplied(color,128);
        assert_eq!(translucent,0x80783c1e);
        let bg=premultiplied(Color(10,20,30),64);
        assert_eq!(over(bg,0),bg);
        assert_eq!(over(bg,premultiplied(color,255)),0xfff0783c);
        assert_eq!(over(0,translucent),translucent);
    }
    #[test]
    fn real_overlay_is_bounded_and_never_opaque_in_glass_modes() {
        let panels=[Panel{x:12,y:12,width:240,height:160,radius:20}];
        for mode in [ThemeMode::Dark,ThemeMode::Light] {
            for q in [Quality::Balanced,Quality::High] {
                let f=GlassFrame::render_overlay(264,184,&panels,Theme::new(mode,q,Motion::Reduced));
                assert!(f.pixels.iter().all(|p| {
                    let a=p>>24;
                    a>0 && a<255 && ((p>>16)&255)<=a && ((p>>8)&255)<=a && (p&255)<=a
                }));
                assert!(f.pixels[(f.height/2*f.width+f.width/2) as usize]>>24 < 120);
                assert!(f.width<=MAX_WIDTH && f.height<=MAX_HEIGHT);
            }
        }
        let large=GlassFrame::render_overlay(7680,4320,&[],theme(Quality::High));
        assert!(large.pixels.len()<=MAX_WIDTH as usize*MAX_HEIGHT as usize);
    }
    #[test]
    fn clear_glass_is_translucent_cool_and_rounded() {
        for mode in [ThemeMode::Dark,ThemeMode::Light] {
            for q in [Quality::Balanced,Quality::High] {
                let f=GlassFrame::render_clear(980,720,&[],Theme::new(mode,q,Motion::Reduced),false);
                let center=f.pixels[(f.height/2*f.width+f.width/2) as usize];
                assert_eq!(f.pixels[0],0);
                assert!((170..=210).contains(&(center>>24)));
                assert!(f.pixels.iter().all(|&p| ((p>>16)&255)<=p>>24 && ((p>>8)&255)<=p>>24 && (p&255)<=p>>24));
                assert!(f.pixels.len()<=MAX_WIDTH as usize*MAX_HEIGHT as usize);
                assert!(GlassFrame::render_clear(980,720,&[],Theme::new(mode,q,Motion::Reduced),true).pixels[0]>>24>0);
            }
        }
    }
    #[test]
    fn memory_is_bounded_even_for_large_windows() {
        let f = GlassFrame::render(7680,4320,&[],theme(Quality::Solid));
        assert!(f.width <= MAX_WIDTH && f.height <= MAX_HEIGHT);
        assert!(f.pixels.len()*4 <= MAX_WIDTH as usize*MAX_HEIGHT as usize*4);
    }
    #[test]
    fn panels_change_scene_and_quality_has_effect() {
        let panels = [Panel{x:8,y:8,width:140,height:100,radius:16}];
        let none = GlassFrame::render(160,120,&[],theme(Quality::Balanced));
        let solid = GlassFrame::render(160,120,&panels,theme(Quality::Solid));
        let glass = GlassFrame::render(160,120,&panels,theme(Quality::Balanced));
        let high = GlassFrame::render(160,120,&panels,theme(Quality::High));
        assert_ne!(none.pixels,glass.pixels);
        assert_ne!(solid.pixels,glass.pixels);
        assert_ne!(high.pixels,glass.pixels);
        assert_eq!(glass.pixels,GlassFrame::render(160,120,&panels,theme(Quality::Balanced)).pixels);
    }
    #[test]
    fn lens_normals_cover_all_edges() {
        let p = Panel{x:0,y:0,width:100,height:100,radius:20};
        assert_eq!(lens_edge(p,5.0,50.0),(-5.0,-1.0,0.0));
        assert_eq!(lens_edge(p,95.0,50.0),(-5.0,1.0,0.0));
        assert_eq!(lens_edge(p,50.0,5.0),(-5.0,0.0,-1.0));
        assert_eq!(lens_edge(p,50.0,95.0),(-5.0,0.0,1.0));
        let (_,nx,ny)=lens_edge(p,5.0,5.0);
        assert!(nx < -0.5 && ny < -0.5);
    }
    #[test]
    fn blur_preserves_constant_field_and_clamps_edges() {
        assert_eq!(blur(&[0x123456;12],4,3,7),vec![0x123456;12]);
        assert_eq!(blur(&[0x000000,0xffffff],2,1,1),vec![0x555555,0xaaaaaa]);
    }
    #[test]
    fn panel_interiors_keep_secondary_text_readable() {
        let p = Panel{x:12,y:12,width:240,height:160,radius:18};
        for mode in [ThemeMode::Dark,ThemeMode::Light] {
            for quality in [Quality::Balanced,Quality::High] {
                let t=Theme::new(mode,quality,Motion::Reduced);
                let f=GlassFrame::render(264,184,&[p],t);
                for y in 0..f.height {
                    for x in 0..f.width {
                        let cx=(x as f32+0.5)*264.0/f.width as f32;
                        let cy=(y as f32+0.5)*184.0/f.height as f32;
                        if lens_edge(p,cx,cy).0 < -14.0 {
                            let bg=unpack(f.pixels[(y*f.width+x) as usize]);
                            assert!(t.palette.secondary_text.contrast_ratio(bg)>=4.5,
                                "{mode:?} {quality:?}: {bg:?}");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn degenerate_geometry_is_safe() {
        let f=GlassFrame::render(0,0,&[Panel{x:0,y:0,width:0,height:-10,radius:8}],theme(Quality::High));
        assert_eq!(f.pixels.len(),1);
    }
}
