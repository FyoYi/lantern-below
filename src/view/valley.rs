//! One terrain key for the lobby, tactical maps and the world.
mod dressing;
use crate::editor::{board::Board,delta::Survey};
pub use dressing::details;
use macroquad::prelude::*;
fn rgb(c: u32) -> Color {
    Color::from_hex(c)
}
pub fn swatch(board: &Board, x: i32, y: i32) -> Color {
    rgb(match board.material(x, y) {
        b'D' => 0x112e4a,
        b'q'=>0x94ae4c,b'j'=>0x468990,b'h'=>0xb99356,b'e'=>0x94b2bc,b'z'=>0xe4f1ef,b'M'=>0x8f5537,b'X'=>0xf3f5ff,b'Y'|b'N'=>0xd83727,b'T'=>0xa26432,
        b'I'=>0x64b1cd, b'a'=>0x988368, b'S' => 0xc3d9dd,
        b'P' => 0x8ea5ac,
        b'x' => 0xa2b5b7,
        b'K' => 0xd0b588,
        b'W' => 0x146388,
        b'~' => 0x75d5ce,
        b'=' => 0xffcc72,
        b's' => 0xb3a779,
        b'r' => 0x978362,
        b'p' => 0x98855f,
        b'g' => 0x59794b,
        b'u' => 0x335747,
        b'm' => 0x87ae48,
        b'l' => 0x72472a,
        b't' => 0x203f37,
        b'o' | b'k' | b'#' => 0x617376,
        b'H' | b'J' => 0xe29861,
        b'G' => 0x86e2e3,
        b'd' => 0xffbf43,
        b'i' | b'A' | b'B' | b'c' | b'b' => 0x593c34,
        b'f' => 0xc69d40,
        _ => 0x45654b,
    })
}
pub fn ground(board: &Board, p: IVec2) {
    ground_at_scorched(board, p, p.as_vec2() * 32., false);
}
pub fn ground_scorched(board: &Board, p: IVec2, scorched: bool) {
    ground_at_scorched(board, p, p.as_vec2() * 32., scorched);
}
#[allow(dead_code)]
pub(crate) fn ground_at(board: &Board, p: IVec2, at: Vec2) {
    ground_at_scorched(board, p, at, false);
}
pub(crate) fn ground_at_scorched(board: &Board, p: IVec2, at: Vec2, scorched: bool) {
    let side=board.side();
    let a = match board.material(p.x,p.y) {
        b'V'|b'C'|b'F'|b'L'|b'E'|b'Q' if board.survey().is_some() => b'p',
        key=>key,
    };
    let x=at.x; let y=at.y;
    let mut seed = (p.x * 541 + p.y * 367) as u32;
    let mut rand = |n: u32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 9) % n) as f32
    };
    let r = |u: f32, v: f32, w: f32, h: f32, c| draw_rectangle(x + u, y + v, w, h, rgb(c));
    match a {
        b'q' => {
            let ripe=(p.x/14+p.y/10)%3==0;
            r(0.,0.,32.,32.,if ripe{0x878748}else{0x567e57});
            for row in 0..4 {
                let y=row as f32*8.;
                r(0.,y,32.,3.,0x729b79);
                for col in 0..4{
                    let x=col as f32*8.+rand(3);
                    r(x,y+4.,6.,2.,0x345936);
                    r(x+1.,y+1.,4.,4.,if ripe{0xc39b38}else{0x91ad37});
                    r(x+2.,y-2.,2.,5.,if ripe{0xffda63}else{0xc9d951});
                    r(x+4.,y,2.,2.,0xf2e789);
                }
            }
        }
        b'h'|b'j'=>{
            r(0.,0.,32.,32.,0xab854a);
            for _ in 0..14{r(rand(28),rand(30),4.,2.,0xd5b267);}
            if a==b'j'{
                for (u,w,c) in [(3.,26.,0x503d2c),(5.,22.,0x315d61),(6.,19.,0x488c8c)]{r(u,0.,w,32.,c);}
                for _ in 0..6{r(7.+rand(13),rand(30),4.,2.,0x8ecbb0);}
                if p.y%10==0 {for i in 0..5{r(1.,i as f32*6.,30.,5.,0xc19055);}}
            }
        }
        b'z'|b'e'=>{
            r(0.,0.,32.,32.,if a==b'z'{0xdcebed}else{0x9abac6});
            for _ in 0..8{let u=rand(21);let v=rand(25);r(u,v,10.,4.,0xb3ceda);r(u+2.,v,9.,2.,0xeaf7fa);}
        }
        b'D' => {
            r(0., 0., 32., 32., 0x112f46);
            for _ in 0..5 {
                r(rand(20), rand(30), rand(8) + 4., 1., 0x225274);
            }
        }
        b'M' => {
            // Sleeper track cut into the ridge, walkable between the rock spurs.
            r(0.,0.,32.,32.,0x63544a);
            for j in 0..4 {let v=j as f32*8.;r(0.,v,32.,7.,0xad7d51);r(rand(12),v+1.,16.,2.,0xd2a671);}
            let axis=|y:f32|(242.+y*0.38-4.*(y*0.08).cos()).round();
            let h=axis(p.y as f32);
            if p.x as f32==h {
                for u in [6.,23.]{
                    for i in 0..16{
                        let t=i as f32/16.;
                        let dx=if t<0.5{(h-axis(p.y as f32-1.))*(t-0.5)}else{(axis(p.y as f32+1.)-h)*(t-0.5)};
                        let a=u+dx*32.;
                        r(a-2.,t*32.,6.,2.,0x263844);r(a,t*32.,2.,2.,0xb9d6dc);
                    }
                }
            }
        }
        b'X' => {
            r(0.,0.,32.,32.,0xe8f3f9);
            for i in 0..4{r(3.+i as f32*8.,0.,2.,32.,0xd5e8f2);}
            for _ in 0..3{r(rand(28),rand(22),2.,rand(8)+2.,0xc1dcea);}
            if !board.material_is(p-IVec2::X,b'X') || !board.material_is(p+IVec2::X,b'X'){
                for j in 0..3 {r(10.,3.+j as f32*10.,12.,5.,0x4b9ec8);}
            }
        }
        b'I' => {
            // Broad, interlocking patches of blue ice instead of a diagonal grid.
            let (u,v)=(p.x as f32,p.y as f32);
            let field=(u*0.18+(v*0.29).cos()).sin()+(v*0.22-(u*0.31).sin()).cos();
            r(0.,0.,32.,32.,if field>0.96{0x76bbcc}else if field< -0.85{0x68afc7}else{0x70b5cb});
            for d in [IVec2::X,-IVec2::X,IVec2::Y,-IVec2::Y]{
                if board.ice(p+d){continue}
                for k in 0..8{let i=k as f32*4.;let h=rand(6)+2.;
                    for (j,c) in [(h+3.,0x558eaa),(h+1.,0x97d5e2),(h,0xe4f3f4)]{
                        if d.x==0{r(i,if d.y<0{0.}else{32.-j},4.,j,c)}else{r(if d.x<0{0.}else{32.-j},i,j,4.,c)}
                    }
                }
            }
            let snow=rand(12) as i32;
            if snow<=2{
                let y=rand(22);let x=rand(16);
                for _ in 0..6{r(x+rand(12),y+rand(9),1.+rand(4),1.+rand(2),0xa9d9e2);}
            }else if snow<=5{
                let x=rand(23);let y=rand(25);
                r(x,y,5.,1.,0xa0d7e6);r(x+4.,y+1.,3.,1.,0x99cfdf);
            }
            if snow==9 || snow==10 {
                let flip=rand(2)==0.;
                let slope=if rand(2)==0.{1.}else{-1.};
                let mut v=10.+rand(12);
                for i in 0..14 {
                    let u=i as f32*2.+2.;
                    v=(v+slope*(rand(4)-0.75)).clamp(2.,29.);
                    let (x,y)=if flip{(v,u)}else{(u,v)};
                    let c=if (3..11).contains(&i){0x539ab5}else{0x66abc2};
                    r(x,y,2.,2.,c);r(x+1.,y-1.,2.,1.,0xb7e4eb);
                    if i==6 {for j in 0..5 {r(x+j as f32,y-j as f32*1.4,1.,2.,0x579eb8);}}
                }
            }
        }
        b'a' => {r(0.,0.,32.,32.,0x98785a);for i in 0..4{r(0.,i as f32*8.,32.,1.,0x554637);}}
        b'K' => {
            // Timber deck on the surveyed quay. Paint its seaward edge, not the gateway.
            r(0.,0.,32.,32.,0x594c3d);
            for i in 0..4 {
                let v=i as f32*8.;
                r(0.,v,31.,7.,if rand(2)==0. {0xaf8b61} else {0xb89974});
                r(0.,v,31.,1.,0xd4bd8f);
                r(3.,v+3.,2.,2.,0x63533b);
                r(27.,v+3.,2.,2.,0x63533b);
            }
            for (dx,dy) in [(0,-1),(0,1),(-1,0),(1,0)] {
                if matches!(board.material(p.x+dx,p.y+dy),b'W'|b'~') {
                    for i in 0..4 {
                        let t=i as f32*8.;
                        let (u,v)=if dx==0 {(t,if dy<0 {0.} else {28.})}
                            else {(if dx<0 {0.} else {28.},t)};
                        r(u,v,4.,4.,0xffcf57);
                    }
                }
            }
        }
        b'x' => {
            r(0.,0.,32.,32.,0xa1b5bc);
            for i in 0..4 {
                let (u,v)=(rand(22),i as f32*8.);
                r(u,v,8.,3.,0x879fa9);
                r(u+1.,v+3.,7.,1.,0xc4d7dc);
            }
        }
        b'S' | b'P' => {
            let path = a == b'P';
            r(0., 0., 32., 32., if path { 0x8da2ae } else { 0xb7cfd5 });
            let dust=if board.survey()==Some(Survey::Frost) && !path {1+rand(3) as i32}else{5};
            for _ in 0..dust {
                let (u, v) = (rand(20), rand(27));
                r(u, v + 2., 12., 2., if path { 0x728998 } else { 0x9cbac8 });
                r(u + 2., v, 9., 2., if path { 0xa7bbc0 } else { 0xdce6df });
            }
            // Subtle pixel-dither drift transitions wherever snow meets non-snow terrain.
            let is_natural_green = |dx: i32, dy: i32| {
                let (nx, ny) = (p.x + dx, p.y + dy);
                if nx < 0 || ny < 0 || nx >= side as i32 || ny >= side as i32 {
                    return false;
                }
                let m = board.material(nx, ny);
                if board.survey()==Some(Survey::Frost) || !matches!(m, b'g' | b'u' | b'm' | b's' | b'r' | b'p') {
                    return false;
                }
                // Obstacles seated on snow terrain never trigger a green grass skirt.
                true
            };
            let is_path_neighbor = |dx: i32, dy: i32| {
                let (nx, ny) = (p.x + dx, p.y + dy);
                nx >= 0
                    && ny >= 0
                    && nx < side as i32
                    && ny < side as i32
                    && board.material(nx, ny) == b'P'
            };
            let is_snow_neighbor = |dx: i32, dy: i32| {
                let (nx, ny) = (p.x + dx, p.y + dy);
                nx >= 0
                    && ny >= 0
                    && nx < side as i32
                    && ny < side as i32
                    && board.material(nx, ny) == b'S'
            };
            let frost_mid = 0x94aca9;
            let grass_edge = 0x627c5e;
            let drift_a = 0xa3bcc4;
            let drift_b = 0x9bb2bc;
            if is_natural_green(0, -1) {
                for i in (0..32).step_by(2) {
                    let h = ((p.x * 7 + i * 3).rem_euclid(5)) as f32;
                    if h > 0. {
                        r(i as f32, 0., 2., h, grass_edge);
                        if h >= 2. && (i + p.x) % 4 == 0 {
                            r(i as f32, h, 2., 2., frost_mid);
                        }
                    }
                }
            }
            if is_natural_green(0, 1) {
                for i in (0..32).step_by(2) {
                    let h = ((p.x * 11 + i * 5).rem_euclid(5)) as f32;
                    if h > 0. {
                        r(i as f32, 32. - h, 2., h, grass_edge);
                        if h >= 2. && (i + p.x) % 4 == 0 {
                            r(i as f32, 30. - h, 2., 2., frost_mid);
                        }
                    }
                }
            }
            if is_natural_green(-1, 0) {
                for i in (0..32).step_by(2) {
                    let w = ((p.y * 7 + i * 3).rem_euclid(5)) as f32;
                    if w > 0. {
                        r(0., i as f32, w, 2., grass_edge);
                        if w >= 2. && (i + p.y) % 4 == 0 {
                            r(w, i as f32, 2., 2., frost_mid);
                        }
                    }
                }
            }
            if is_natural_green(1, 0) {
                for i in (0..32).step_by(2) {
                    let w = ((p.y * 11 + i * 5).rem_euclid(5)) as f32;
                    if w > 0. {
                        r(32. - w, i as f32, w, 2., grass_edge);
                        if w >= 2. && (i + p.y) % 4 == 0 {
                            r(30. - w, i as f32, 2., 2., frost_mid);
                        }
                    }
                }
            }
            // Broken snow scatter where snow (S) meets gray stone snow-path (P).
            let path_edge = |dx: i32, dy: i32| {
                if path { is_snow_neighbor(dx, dy) } else { is_path_neighbor(dx, dy) }
            };
            if path_edge(0, -1) {
                for i in (0..32).step_by(2) {
                    let h = 2. + ((p.x * 5 + i * 7).rem_euclid(3)) as f32;
                    if (p.x * 3 + i).rem_euclid(4) != 0 {
                        let c = if (i + p.x) % 4 == 0 { drift_a } else { drift_b };
                        r(i as f32, 0., 2., h, c);
                    }
                }
            }
            if path_edge(0, 1) {
                for i in (0..32).step_by(2) {
                    let h = 2. + ((p.x * 9 + i * 3).rem_euclid(3)) as f32;
                    if (p.x * 5 + i).rem_euclid(4) != 0 {
                        let c = if (i + p.x) % 4 == 0 { drift_a } else { drift_b };
                        r(i as f32, 32. - h, 2., h, c);
                    }
                }
            }
            if path_edge(-1, 0) {
                for i in (0..32).step_by(2) {
                    let w = 2. + ((p.y * 5 + i * 7).rem_euclid(3)) as f32;
                    if (p.y * 3 + i).rem_euclid(4) != 0 {
                        let c = if (i + p.y) % 4 == 0 { drift_a } else { drift_b };
                        r(0., i as f32, w, 2., c);
                    }
                }
            }
            if path_edge(1, 0) {
                for i in (0..32).step_by(2) {
                    let w = 2. + ((p.y * 9 + i * 3).rem_euclid(3)) as f32;
                    if (p.y * 5 + i).rem_euclid(4) != 0 {
                        let c = if (i + p.y) % 4 == 0 { drift_a } else { drift_b };
                        r(32. - w, i as f32, w, 2., c);
                    }
                }
            }
        }
        b'W' | b'~' => {
            let deep = a == b'W';
            r(0., 0., 32., 32., if deep { 0x175675 } else { 0x488f91 });
            for _ in 0..7 {
                let u = rand(22);
                let v = rand(30);
                r(
                    u,
                    v,
                    rand(7) + 4.,
                    2.,
                    if deep { 0x276e88 } else { 0x79b5a5 },
                );
            }
            r(rand(15), rand(28), 10., 1., 0x9cdadc);
            if !deep {
                let wave = rand(15);
                r(wave, 8., 12., 1., 0xa4e6d2);
                r(wave+9., 9., 6., 1., 0x8fcfc0);
                // Coastal pixel foam along non-water banks.
                let is_water = |dx: i32, dy: i32| matches!(board.material(p.x + dx, p.y + dy), b'W' | b'~' | b'D');
                if !is_water(0, -1) { r(0., 0., 32., 2., 0x8fd2c8); }
                if !is_water(0, 1) { r(0., 30., 32., 2., 0x8fd2c8); }
                if !is_water(-1, 0) { r(0., 0., 2., 32., 0x8fd2c8); }
                if !is_water(1, 0) { r(30., 0., 2., 32., 0x8fd2c8); }
            } else {
                // Depth transition step where deep water meets shallow shoals.
                if board.material(p.x, p.y - 1) == b'~' { r(0., 0., 32., 3., 0x276e88); }
                if board.material(p.x, p.y + 1) == b'~' { r(0., 29., 32., 3., 0x276e88); }
                if board.material(p.x - 1, p.y) == b'~' { r(0., 0., 3., 32., 0x276e88); }
                if board.material(p.x + 1, p.y) == b'~' { r(29., 0., 3., 32., 0x276e88); }
            }
        }
        b'=' => {
            r(0., 0., 32., 32., 0x49382e);
            for j in 0..4 {
                let u = j as f32 * 8.;
                r(u, 0., 7., 32., 0xab7040);
                r(u, 0., 2., 32., 0xd99d55);
                r(u + 3., rand(16), 1., 11., 0x855532);
            }
            if board.survey()==Some(Survey::Delta) && p.y > 345 && p.y % 3 == 0 {
                let u = if p.x % 2 == 0 { 0. } else { 22. };
                r(u, 9., 10., 11., 0x352923);
                r(u, 6., 10., 9., 0x644033);
                r(u + 1., 5., 8., 6., 0xd69b61);
                r(u + 3., 7., 4., 2., 0x93613c);
                r(u, 12., 10., 2., 0xdfbe81);
            }
            for j in [0., 27.] {
                r(0., j, 32., 4., 0x654231);
                r(0., j, 32., 1., 0xffc466);
                r(7., j, 2., 2., 0x272e31);
            }
        }
        b'i' | b'A' | b'B' | b'd' | b'c' | b'b' => {
            r(0., 0., 32., 32., 0x3c2b28);
            for j in 0..4 {
                let v = j as f32 * 8.;
                r(
                    0.,
                    v,
                    32.,
                    7.,
                    if rand(3) == 0. { 0x80583d } else { 0x714b36 },
                );
                r(0., v, 32., 1., 0x966545);
                r(rand(18), v + 3., 10., 1., 0x5c3d31);
            }
            if a == b'd' {
                r(0., 0., 32., 32., 0x663e26);
                r(0., 0., 5., 32., 0xffc45e);
                r(27., 0., 5., 32., 0xffc45e);
                r(5., 1., 4., 29., 0xbf5422);
                r(8., 3., 1., 26., 0xffda73);
                for u in [11., 17., 23.] {
                    r(u, 24., 3., 3., 0xe5aa5a);
                }
            } else if board.survey().is_some()
                && let Some((index, &(x, y, w, h))) =
                    board.survey().unwrap().map().homes.iter().enumerate().find(
                        |(_, (x, y, w, h))| p.x >= *x && p.x < x + w && p.y >= *y && p.y < y + h,
                    )
            {
                let (u, v) = (p.x - x, p.y - y);
                let theme = index % 5;
                if board.survey()==Some(Survey::Frost) && index%3==1 {
                    r(0.,0.,32.,32.,0x434e5a);
                    r(1.,1.,30.,30.,0x667684);
                    for k in [3.,27.]{for j in [3.,27.]{r(k,j,2.,2.,0x344052);}}
                    if v==1 || v==h-2{for k in [0.,8.,16.,24.]{r(k,12.,4.,7.,0xf2b344);}}
                }else if board.survey()==Some(Survey::Archipelago) && index%3!=0 {
                    for j in [0.,8.,16.,24.]{
                        r(0.,j,32.,7.,0x92714e);r(0.,j,32.,1.,0xb89b6a);r(2.,j+2.,2.,2.,0x483c37);
                    }
                    if u==1 || u==w-2 {r(6.,0.,6.,32.,0x315555);r(7.,0.,1.,32.,0x70b8ac);}
                }else if theme == 3 && board.survey()==Some(Survey::Delta) {
                    for i in [0., 16.] {
                        for j in [0., 16.] {
                            r(i, j, 16., 16., 0x505d59);
                            r(
                                i + 1.,
                                j + 1.,
                                15.,
                                15.,
                                if i == j { 0x879084 } else { 0x737e78 },
                            );
                            r(i + 2., j + 1., 13., 1., 0x9da397);
                        }
                    }
                } else if theme == 4 {
                    for i in [2., 27.] {
                        r(i, 0., 3., 32., 0x554238);
                        for j in [3., 19.] {
                            r(i, j, 2., 2., 0xb68a59);
                        }
                    }
                    if (u + v) % 4 == 0 {
                        for _ in 0..8 {
                            r(rand(24), rand(26), 4., 1., 0xc9a161);
                        }
                    }
                } else if theme == 1 && (u == 1 || u == w - 2) {
                    r(0., 0., 32., 32., 0x46372d);
                    for k in [4., 25.] {
                        r(k, 0., 2., 32., 0x946742);
                    }
                } else if theme == 2 && v >= h - 3 {
                    r(0., 1., 32., 2., 0x583626);
                }
            } else if p.y % 4 == 0 {
                r(0., 0., 32., 24., 0x5c3930);
                r(0., 3., 32., 17., 0x8b4035);
                r(0., 5., 32., 2., 0xdf9760);
                r(0., 16., 32., 2., 0xdf9760);
            }
        }
        _ => {
            let sand = matches!(a, b's' | b'r' | b'p');
            let in_snow = board.survey()==Some(Survey::Frost);
            if in_snow {
                r(0., 0., 32., 32., 0xb7cfd5);
                for _ in 0..5 {
                    let (u, v) = (rand(20), rand(27));
                    r(u, v + 2., 12., 2., 0x9cbac8);
                    r(u + 2., v, 9., 2., 0xdce6df);
                }
                return;
            }
            r(
                0.,
                0.,
                32.,
                32.,
                if sand {
                    if a == b's' {
                        0xac9967
                    } else if a == b'p' {
                        0x796445
                    } else {
                        0x8a734f
                    }
                } else if a == b'f' {
                    0x726736
                } else if a == b'g' {
                    0x506d39
                } else if a == b'u' {
                    0x294a38
                } else if a == b'm' {
                    0x597142
                } else if side >= 255 {
                    0x3b5b3a
                } else if (p.x / 8 + p.y / 6) % 3 == 0 {
                    0x344f39
                } else {
                    0x385a40
                },
            );
            for _ in 0..11 {
                let u = rand(29);
                let v = rand(29);
                if sand {
                    r(
                        u,
                        v,
                        4.,
                        2.,
                        if rand(2) == 0. { 0xab905f } else { 0x746347 },
                    );
                } else {
                    r(u, v, 3., 2., 0x253e33);
                    r(
                        u + 1.,
                        v - 2.,
                        2.,
                        3.,
                        if a == b'f' { 0xc8af4d } else { 0x68844c },
                    );
                }
            }
            if !scorched && board.cover(p) {
                let straw = a == b'f';
                let (shade, stalk, tip) = if straw {
                    (0x67431f, 0xc18a32, 0xffdb73)
                } else {
                    (0x213d29, 0x58822c, 0xaed754)
                };
                for row in 0..3 {
                    for col in 0..4 {
                        let u = col as f32 * 8. + rand(3);
                        let v = row as f32 * 10. + 10.;
                        r(u, v - 6., 7., 8., shade);
                        for n in 0..3 {
                            let h = 7. + rand(7);
                            let blade = u + n as f32 * 2.;
                            r(blade, v - h, 2., h, stalk);
                            r(blade + n as f32 - 1., v - h - 2., 2., 5., tip);
                            if straw {
                                r(blade, v - h, 3., 2., tip);
                            }
                        }
                        if straw {
                            r(u, v - 4., 6., 2., shade);
                        }
                    }
                }
            }
            if side >= 255 && (sand || a == b'f') {
                // Fray only the dry margin. Never paint grass over impassable water.
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if p.x <= 0 || p.y <= 0 || p.x >= side as i32 - 1 || p.y >= side as i32 - 1 {
                        continue;
                    }
                    let color = match board.material(p.x + dx, p.y + dy) {
                        b'g' => 0x506d39,
                        b'u' => 0x294a38,
                        b'm' => 0x597142,
                        b'.' | b't' | b'o' | b'k' | b'l' => 0x3b5b3a,
                        _ => continue,
                    };
                    for j in 0..8 {
                        let t = 4. * j as f32;
                        let h = rand(7) + 1.;
                        if dx == 0 {
                            r(t, if dy < 0 { 0. } else { 32. - h }, 4., h, color);
                        } else {
                            r(if dx < 0 { 0. } else { 32. - h }, t, h, 4., color);
                        }
                    }
                }
            }
            if !scorched && side >= 255 && matches!(a, b'g' | b'.' | b'u') && rand(5) == 0. {
                let u = rand(17) + 2.;
                let v = rand(17) + 8.;
                for dx in [0., 5., 9.] {
                    let h = 4. + rand(6);
                    r(u + dx, v - h, 2., h + 2., 0x243f30);
                    r(
                        u + dx,
                        v - h,
                        3.,
                        3.,
                        if a == b'g' { 0xf1cc64 } else { 0xa6be7a },
                    );
                }
            }
            if !scorched && matches!(a, b's' | b'm') && !(board.survey()==Some(Survey::Delta) && p.y > 345 && a == b's') {
                for _ in 0..5 {
                    let u = rand(26);
                    let v = rand(22);
                    r(u, v, 2., 10., 0x546638);
                    r(u, v - 4., 3., 6., 0xf6d88c);
                }
            }
            if scorched {
                draw_rectangle(x, y, 32., 32., Color::new(0.08, 0.06, 0.06, 0.44));
                for _ in 0..7 {
                    let u = rand(24);
                    let v = rand(24);
                    let w = 4. + rand(6);
                    let h = 2. + rand(4);
                    draw_rectangle(x + u, y + v, w, h, Color::new(0.11, 0.09, 0.08, 0.62));
                }
                for _ in 0..4 {
                    let u = rand(26);
                    let v = rand(26);
                    r(u, v, 2., 1., 0x5c4f49);
                }
            }
        }
    }
    // Chamfer both sides of each turn on passable ground only. The
    // outline never crosses a wall, a threshold, a field or the shoreline.
    if !scorched && matches!(a,b'r'|b'p'|b'P'|b'x'|b'g'|b'u'|b'S'|b'.') {
        let track = |k| matches!(k,b'r'|b'p'|b'P'|b'x');
        let open = |k| matches!(k,b'g'|b'u'|b'S'|b'.');
        let color = |k| match k {
            b'x'=>0xa1b5bc,b'P'=>0x8da2ae,b'r'=>0x8a734f,b'p'=>0x796445,
            b'S'=>0xb7cfd5,b'g'=>0x506d39,b'u'=>0x294a38,_=>0x3b5b3a,
        };
        let at = |dx,dy| {
            let t=p+ivec2(dx,dy);
            if board.in_bounds(t) {board.material(t.x,t.y)} else {b'#'}
        };
        for dx in [-1,1] {
            for dy in [-1,1] {
                let h=at(dx,0);
                let v=at(0,dy);
                if (track(a)&&open(h)&&open(v)) || (open(a)&&track(h)&&track(v)) {
                    let c=color(h);
                    for j in 0..5 {
                        let w=10.-2.*j as f32;
                        let u=if dx<0 {0.} else {32.-w};
                        let v=if dy<0 {j as f32*2.} else {30.-j as f32*2.};
                        r(u,v,w,2.,c);
                    }
                }
            }
        }
    }
}
pub fn wall(b: &crate::editor::combat::Battle, p: IVec2) -> bool {
    let board=&b.board;
    let side = board.side();
    let x = p.x as f32 * 32.;
    let y = p.y as f32 * 32.;
    let r = |u: f32, v: f32, w: f32, h: f32, c| draw_rectangle(x + u, y + v, w, h, rgb(c));
    match board.material(p.x, p.y) {
        b't' if side >= 255 && size(p) > 0 => {
            // 2.5D tree root base only (opaque); upper trunk + foliage render in canopy() with smooth player fade.
            draw_ellipse(
                x + 15.,
                y + 25.,
                22.,
                9.,
                0.,
                Color::new(0.03, 0.12, 0.09, 0.42),
            );
            for (u, v, w, h, c) in [
                (6., 25., 20., 6., 0x30252a),
                (10., 21., 12., 9., 0x402825),
                (12., 21., 8., 8., 0x815237),
                (13., 21., 2., 7., 0xbc8051),
                (17., 22., 2., 6., 0x53352a),
            ] {
                r(u, v, w, h, c);
            }
        }
        b'd' => {
            r(0., -6., 32., 38., 0x392324);
            for i in 0..5 {
                let u = 3. + i as f32 * 5.;
                r(u, -3., 4., 32., 0xad5426);
                r(u, -3., 1., 32., 0xe98b38);
            }
            for u in [0., 28.] {
                r(u, -7., 4., 39., 0xffc35e);
                r(u + 1., -4., 1., 34., 0x884223);
            }
            for v in [-5., 22.] {
                r(3., v, 25., 5., 0x643121);
                r(4., v, 23., 1., 0xf7b04e);
            }
            r(20., 8., 6., 9., 0x372222);
            r(21., 9., 5., 4., 0xffdf65);
        }
        b'G' if b.board.broken_pane(p) => {
            r(0., 22., 32., 10., 0x513d39);
            r(0., 22., 32., 3., 0xddad7d);
            for u in [0., 29.] {
                r(u, -5., 3., 28., 0x233d43);
            }
            for (u, v) in [(4., 18.), (7., 21.), (19., 20.), (26., 17.)] {
                draw_triangle(
                    vec2(x + u, y + v),
                    vec2(x + u - 1., y + 23.),
                    vec2(x + u + 3., y + 23.),
                    rgb(0xa6edee),
                );
            }
            if let Some(&(_, time)) = b
                .shattered
                .iter()
                .rev()
                .find(|&&(i, _)| board.house_panes()[i as usize] == p)
            {
                let t = (b.time - time) / 0.32;
                if (0.0..1.).contains(&t) {
                    for i in 0..11 {
                        let dir = Vec2::from_angle(i as f32 * 2.4);
                        let a = vec2(
                            x + 7. + (i * 7 % 19) as f32,
                            y + 5. + (i * 11 % 13) as f32 + 19. * t * t,
                        ) + dir * (t * (10. + (i % 4) as f32 * 4.));
                        draw_triangle(
                            a + dir * 3.,
                            a - dir.perp() * 1.3,
                            a + dir.perp() * 1.3,
                            Color::new(0.77, 1., 1., 1. - t),
                        );
                    }
                }
            }
        }
        b'G' => {
            draw_rectangle(x, y - 5., 32., 33., Color::new(0.31, 0.79, 0.88, 0.45));
            for u in [0., 15., 29.] {
                r(u, -5., 3., 34., 0x233d43);
                r(u, -4., 1., 31., 0x9fd4cf);
            }
            for u in [4., 19.] {
                for i in 0..5 {
                    r(u + i as f32 * 2., 10. - i as f32 * 2., 2., 4., 0xb8eeec);
                }
            }
            for v in [-7., 21., 26.] {
                r(0., v, 32., 6., 0x513d39);
                r(0., v, 32., 2., 0xddad7d);
            }
        }
        b't' => {
            // 2.5D sapling root/stump base only; upper trunk + pine layers render in canopy() with smooth fade.
            draw_ellipse(
                x + 16.,
                y + 26.,
                14.,
                6.,
                0.,
                Color::new(0.03, 0.12, 0.09, 0.36),
            );
            r(10., 22., 12., 8., 0x30252a);
            r(11., 21., 10., 8., 0x543937);
            r(13., 21., 4., 7., 0xab7445);
        }
        b'H' | b'J' => {
            let at = |dx, dy| board.material(p.x + dx, p.y + dy);
            let [n, e, s, w] = [(0, -1), (1, 0), (0, 1), (-1, 0)]
                .map(|(a, b)| matches!(at(a, b), b'H' | b'J' | b'G' | b'd'));
            let roof = if board.survey()==Some(Survey::Frost){0xb6d5e1}else if board.survey()==Some(Survey::Archipelago){0x337b81}else if at(0, 0) == b'H' { 0x476173 } else { 0x984737 };
            let south = at(0, -1) == b'i';
            let west = at(1, 0) == b'i';
            let face = if south { 0xb7774b } else { 0x8c6145 };
            r(0., 0., 32., 32., 0x302935);
            if !s {
                r(0., 4., 32., 25., face);
                for v in [10., 19., 27.] {
                    r(0., v, 32., 2., 0x634331);
                    r(0., v + 2., 32., 1., 0xd59765);
                    r(if v == 19. { 18. } else { 5. }, v - 6., 1., 6., 0x714534);
                }
            }
            let top = if n { 0. } else { -8. };
            let h = if s { 32. - top } else { 16. };
            r(0., top, 32., h, roof);
            for u in [0., 8., 16., 24.] {
                r(u, top, 2., h, 0x302e38);
                r(u + 2., top, 1., h, 0xb7835c);
            }
            if !n && board.snow(p) {
                r(0., top - 2., 32., 7., 0x849eae);
                r(0., top - 3., 32., 5., 0xe0eae3);
                for x in [4., 13., 25.] {
                    r(x, top, 3., 7., 0xc6dfe5);
                }
            } else if !n {
                r(0., top, 32., 3., 0xe4ae70);
            }
            if !s {
                r(0., 7., 32., 3., 0x3c3232);
                r(0., 7., 32., 1., 0xe4ae70);
            }
            for (u, end) in [(0., !w), (27., !e)] {
                if end {
                    r(u, top, 5., 32. - top, 0x50352c);
                    r(
                        u + 1.,
                        top,
                        2.,
                        32. - top,
                        if west { 0xe7b77e } else { 0xaa7555 },
                    );
                }
            }
            if (n || s) && (w || e) {
                r(10., top, 12., h, 0x283444);
                r(12., top, 8., h, roof);
                r(12., top, 1., h, 0xe8b175);
            }
            // District architecture fits the solid wall footprint and never spans a door.
            if !s && board.snow(p) {
                if p.y>265 && (115..215).contains(&p.x) {
                    // Alpine station, red enamel fascia with reflective chevrons.
                    r(0.,7.,32.,18.,0x882c26);r(0.,8.,32.,4.,0xde5030);
                    for j in 0..5{let u=j as f32*3.;r(2.+u,11.+u*0.6,4.,4.,0xffecd2);r(26.-u,11.+u*0.6,4.,4.,0xffecd2);}
                    r(0.,25.,32.,3.,0x3a3441);
                }else if p.y<130 && p.x>220{
                    // Mine sheds use riveted steel lintels and black/yellow markings.
                    r(0.,7.,32.,21.,0x394455);
                    for j in 0..4{let u=j as f32*8.;r(u,8.,5.,18.,0x5d7584);r(u+1.,9.,2.,2.,0xabc3c9);}
                    r(0.,19.,32.,6.,0x282633);
                    for j in 0..3{for k in 0..3{r(2.+10.*j as f32+k as f32*2.,19.+k as f32*2.,5.,2.,0xf3b646);}}
                }else if p.x<125 && p.y<155{
                    // Logging cabins have alternating log courses and projecting end grain.
                    for j in 0..3{let v=9.+j as f32*7.;r(0.,v,32.,6.,0x74412c);r(0.,v,32.,2.,0xbb7541);
                        for u in [1.,25.]{r(u,v,6.,6.,0xe3a562);r(u+2.,v+2.,2.,2.,0x844d2c);}}
                }else if p.x%3==0{
                    // Frosted gable vents on the market street.
                    r(6.,6.,20.,16.,0x27475c);r(8.,8.,16.,11.,0x7eb6bf);
                    for u in [11.,18.]{r(u,7.,2.,14.,0x314359);}
                    r(4.,4.,24.,4.,0xe9f7f8);
                }
            }else if !s && board.survey()==Some(Survey::Delta) && p.y<80{
                // Drying racks and rice sheaves on northern farmhouse walls.
                r(0.,9.,32.,3.,0x432e21);
                for u in [4.,14.,24.]{r(u,11.,3.,10.,0xd89931);r(u-2.,17.,7.,7.,0xe8bb4c);
                    r(u-1.,14.,5.,2.,0x813527);r(u,18.,1.,7.,0xf8e78a);}
            }
            if lamp_site([n, e, s, w], at(-1, 0), at(1, 0)) && (p.x + p.y) % 3 == 0 {
                // Warm lantern halo casts atmospheric amber glow onto adjacent walls & floor.
                let pulse = 0.88 + 0.12 * (b.time * 3.2 + (p.x + p.y) as f32).sin();
                draw_circle(x + 16., y + 18., 28., Color::new(1.0, 0.72, 0.28, 0.08 * pulse));
                draw_circle(x + 16., y + 18., 16., Color::new(1.0, 0.80, 0.38, 0.14 * pulse));
                r(10., 10., 12., 16., 0x572f24);
                r(11., 12., 10., 11., 0xdf6d28);
                r(13., 13., 6., 8., 0xffdb79);
            }
        }
        b'A' | b'B' | b'Q' | b'C' | b'V' | b'F' | b'E' | b'L' | b'b' | b'c' if board.survey().is_some() => dressing::furniture(board.survey().unwrap(),p),
        b'b' => {
            r(0., 0., 32., 32., 0x392421);
            r(2., 0., 28., 32., 0xa06946);
            r(4., 0., 24., 32., 0x306272);
            r(6., 0., 3., 32., 0x619892);
            if board.material(p.x, p.y - 1) != b'b' {
                r(6., 2., 20., 11., 0xffdfac);
                r(4., 16., 24., 4., 0xd3a45a);
            } else {
                r(2., 28., 28., 4., 0x6c4330);
            }
        }
        b'l' if board.survey().is_some() && (p.x+3*p.y).rem_euclid(5)==0 => dressing::field_crate(p),
        b'k' if board.survey()==Some(Survey::Archipelago) && p.x == 27 && (173..=174).contains(&p.y) => {
            // Stacked insulated fish chests, aligned with their real cover cells.
            r(0.,0.,32.,32.,0x233742);
            r(1.,1.,30.,29.,0x784530);
            r(2.,2.,28.,20.,0xf6d3a4);
            r(3.,4.,26.,17.,0x418484);
            for y in [5.,10.,15.] {
                r(4.,y,24.,2.,0x62b1a6);
            }
            for x in [5.,24.] {
                r(x,1.,3.,29.,0x333c43);
                r(x,2.,1.,20.,0x9bafb1);
                r(x,23.,3.,3.,0xd5af6d);
            }
            r(9.,23.,14.,5.,0xbc7248);
            r(13.,24.,6.,2.,0x512d29);
            let x=if p.y==173 {10.} else {13.};
            r(x,8.,9.,5.,0xffe3bd);
            r(x+8.,7.,3.,7.,0xf09967);
            r(x+1.,9.,2.,2.,0x294153);
        }
        b'k' if board.survey()==Some(Survey::Archipelago) && p.x == 32 && (175..=176).contains(&p.y) => {
            // West Market booth: two high stone cells on the road side of the quay.
            // The eaves stay inside the footprint, clear of the adjacent boarding lane.
            r(0.,0.,32.,32.,0x273840);
            r(2.,0.,28.,30.,0xdbb78a);
            for y in [4.,13.,22.] {
                r(2.,y,28.,2.,0xb99163);
            }
            if p.y==175 {
                r(2.,2.,28.,30.,0x317779);
                r(3.,2.,26.,2.,0x96dbbd);
                for x in [5.,11.,17.,23.] {
                    r(x,4.,3.,28.,0x18485a);
                    r(x,4.,1.,28.,0x73b5a3);
                }
                r(12.,8.,9.,12.,0x193849);
                r(13.,8.,7.,8.,0xd2673d);
                r(14.,8.,6.,2.,0xffda73);
            } else {
                r(2.,0.,28.,5.,0x1b4c54);
                r(4.,6.,24.,15.,0x573836);
                r(6.,7.,20.,12.,0x143b51);
                for x in [7.,17.] {
                    r(x,8.,8.,6.,0x6baba9);
                    r(x,8.,3.,4.,0xb7debd);
                }
                r(2.,18.,28.,4.,0x995735);
                r(2.,18.,28.,1.,0xfacc80);
                for x in [2.,10.,18.,26.] {
                    r(x,2.,4.,5.,0xf2e2ba);
                    r(x+1.,7.,3.,1.,0xada07d);
                    if x < 26. { r(x+4.,2.,4.,6.,0xcf5435); }
                }
                r(2.,25.,28.,5.,0x765849);
            }
        }
        b'k' if board.survey()==Some(Survey::Archipelago) && p==ivec2(195,316)=>{
            // South harbour's striped light stands on an indestructible plinth.
            r(0.,6.,32.,26.,0x1c3545);r(2.,4.,28.,22.,0x547485);
            for i in 0..5{
                let h=i as f32*10.;
                r(3.+i as f32,4.-h,26.-2.*i as f32,11.,if i%2==0{0xf5e6c5}else{0xbf4a36});
                r(20.-i as f32,4.-h,9.,10.,if i%2==0{0xc7b99e}else{0x853934});
            }
            r(2.,-39.,28.,5.,0x253748);r(6.,-53.,20.,14.,0x33475a);
            r(8.,-51.,16.,10.,0xffb341);r(13.,-51.,5.,10.,0xfff4a4);
            r(4.,-56.,24.,4.,0x813827);r(9.,-60.,14.,4.,0xdb6640);r(15.,-68.,2.,8.,0x233949);
        }
        b'T'=>{
            r(0.,5.,32.,27.,0x493227);
            for i in 0..3{
                let v=4.+i as f32*9.;
                r(0.,v,32.,7.,0x92562e);
                r(0.,v,32.,2.,0xd3904d);
                r(2.,v+3.,18.,1.,0x603821);
                if !board.material_is(p+IVec2::X,b'T'){
                    draw_circle(x+27.,y+v+3.,4.,rgb(0xf3c891));
                    draw_circle(x+27.,y+v+3.,2.,rgb(0xb5773e));
                }
            }
            if p.x%2==0{r(8.,3.,4.,26.,0x303e41);r(9.,3.,1.,25.,0x8fa5a7);}
            r(0.,1.,32.,4.,0xe4f6f9);r(2.,4.,14.,3.,0xc4dce5);
        }
        b'N'=>{
            r(3.,20.,25.,10.,0x94b6c7);
            r(7.,15.,18.,10.,0xd2432e);
            r(11.,-10.,4.,33.,0x37465a);
            r(13.,-10.,18.,12.,0xf34a25);
            r(13.,-6.,16.,4.,0xffefc1);
            r(7.,13.,18.,4.,0xfafafa);
        }
        b'Y'=>{
            r(4.,23.,24.,8.,0x456079);
            r(13.,-29.,7.,55.,0x284258);
            r(16.,-28.,2.,53.,0x96b8c7);
            r(-4.,-28.,41.,5.,0x192c48);
            for j in [-3.,28.]{r(j,-33.,8.,7.,0x687e8e);}
            r(17.,-25.,3.,12.,0x283741);
            r(4.,-14.,27.,24.,0x742922);
            r(5.,-13.,25.,20.,0xed4b30);
            r(7.,-10.,21.,11.,0x123c52);
            r(9.,-8.,8.,6.,0x62aec6);
            r(18.,-10.,2.,13.,0xefeac4);
            r(5.,3.,25.,2.,0xffdb89);
            r(3.,-16.,29.,4.,0xe6f6fa);
        }
        b'k' if board.survey()==Some(Survey::Frost) && p==ivec2(144,41)=>{
            // Aurora station's survey mast has a solid stone equipment base.
            r(1.,6.,30.,26.,0x263748);r(3.,8.,26.,18.,0xa93f32);r(3.,7.,26.,4.,0xf9f5e3);
            for i in 0..4{r(6.+i as f32*5.,14.,3.,8.,0x532f31);}
            for i in 0..6{
                let h=8.-i as f32*10.;let w=10.-i as f32;
                r(14.-w,h-10.,3.,11.,0x3a4659);r(14.+w,h-10.,3.,11.,0x3a4659);
                r(14.-w,h-9.,w*2.+3.,2.,if i%2==0{0xe25930}else{0xf8f3d6});
                draw_line(x+15.-w,y+h,x+15.+w,y+h-9.,2.,rgb(0x687888));
            }
            r(14.,-70.,3.,18.,0x293441);r(12.,-72.,7.,6.,0xff5d32);r(15.,-65.,24.,8.,0xd6502e);r(23.,-65.,5.,8.,0xffedc2);
        }
        b'o'|b'k' if board.survey()==Some(Survey::Frost) && p.x>225 && p.x<312 && p.y<127=>{
            // Exposed iron-bearing rock on the two sides of the cutting.
            let high=board.material(p.x,p.y)==b'k';
            let edge=|x,y|!matches!(board.material(p.x+x,p.y+y),b'k'|b'o');
            let v=if high{-4.}else{8.};
            let hue=(p.x*3+p.y*5+p.x*p.y).rem_euclid(12);
            if !edge(0,-1)&&!edge(0,1){
                r(0.,0.,32.,32.,if hue<6{0x49566a}else{0x506079});
                for j in 0..5{
                    let x=(hue*7+j*11)%24;let y=(hue*11+j*3)%28;
                    r(x as f32,y as f32,8.,5.,if (j+hue)%5==1{0xa46841}else{0x384555});
                    r(x as f32+1.,y as f32,7.,2.,0x768790);
                }
                if edge(1,0){r(26.,0.,6.,32.,0x27374c);}
                if edge(-1,0){r(0.,0.,5.,32.,0x263448);}
                if hue<4{r(0.,0.,24.,8.,0x93a7bd);r(0.,0.,17.,5.,0xdceaf0);}
                return true;
            }
            let seed=(p.x*59+p.y*133).rem_euclid(19);
            r(0.,v+5.,32.,27.-v,0x27374c);
            for j in 0..4{
                let h=v+5.+((seed+j*3)%7) as f32;
                r(j as f32*8.,h,8.,28.-h,if j%2==0{0x495364}else{0x566579});
                if (seed+j)%3==0{r(j as f32*8.+1.,h+5.,5.,4.,0xb47141);r(j as f32*8.+3.,h+3.,5.,3.,0xe4a35d);}
            }
            r(0.,v+1.,32.,7.,0xc2d6df);r(seed as f32,v-2.,13.,7.,0xf5ffff);
            if p==ivec2(268,57) || p==ivec2(261,60) || edge(1,0)&&hue==1{
                r(2.,4.,28.,20.,0x182330);r(4.,7.,24.,14.,0xba6530);
                for j in 0..4 {r(5.+j as f32*6.,9.,3.,11.,0x523828);}
                r(0.,0.,32.,6.,0xf3ba53);r(4.,24.,6.,6.,0x151f2a);r(22.,24.,6.,6.,0x151f2a);
            }
        }
        b'o'|b'k' if board.survey()==Some(Survey::Frost)=>{
            let high=board.material(p.x,p.y)==b'k';
            let seed=(p.x*79+p.y*311+p.x*p.y*19).rem_euclid(113);
            let y=if high{-5.}else{6.}+(seed%5) as f32;
            let peak=4.+(seed%15) as f32;
            let ridge=|dx,dy|matches!(board.material(p.x+dx,p.y+dy),b'o'|b'k');
            let left=if ridge(-1,0){0.}else{2.};
            let right=if ridge(1,0){32.}else{30.};
            let depth=if ridge(0,1){32.}else{30.};
            let top=if ridge(0,-1){0.}else{y+6.};
            r(left,top,right-left,depth-top,0x456985);
            r(left,top,right-left,depth-top-if ridge(0,1){0.}else{6.},0x7297ad);
            if ridge(0,-1){r(left,0.,right-left,14.,0xb3d2e2);}
            if ridge(0,1){r(left,17.,right-left,15.,0x9cbed1);}
            if !ridge(0,1) {r(left,27.,right-left,3.,0x324c63);}
            if ridge(-1,0){r(0.,y+7.,9.,7.,0xc1dfed);}
            if ridge(1,0){r(23.,y+7.,9.,7.,0xc1dfed);}
            r(peak,y,9.,9.,0xe8f7fa);
            r(peak-3.,y+3.,15.,7.,0xd8ebf1);
            r(3.,y+6.,26.,6.,0xa4cad9);
            r(peak-2.,y+5.,12.,7.,0xf6fcff);
            for j in 0..4 {
                let x=3.+7.*j as f32;
                let h=((seed>>j)%8) as f32;
                r(x,y+9.+h,6.,4.,0x82acbf);
                r(x,y+6.+h,5.,3.,0xc1dfe7);
            }
        }
        b'o' if board.survey().is_some() && (p.x+7*p.y).rem_euclid(4)==0 => {
            // Broken courses retain the same low stone collision footprint.
            for (u,v,w) in [(0.,18.,16.),(16.,18.,16.),(1.,8.,10.),(11.,8.,20.),(4.,0.,14.)] {
                r(u,v,w,12.,0x343a37);
                r(u+1.,v,w-2.,9.,0x68746d);
                r(u+1.,v,w-2.,3.,0xabb099);
            }
            r(4.,7.,8.,3.,0x748949);
        }
        b'l' => {
            r(0., 7., 32., 24., 0x202e27);
            for v in [4., 16.] {
                r(0., v, 32., 12., 0x4b3328);
                r(0., v, 29., 8., 0x99653b);
                r(0., v, 29., 2., 0xc78b49);
                r(26., v + 1., 6., 9., 0xd2a469);
                r(28., v + 3., 3., 5., 0x80462f);
            }
        }
        b'k' if side >= 255 => {
            r(0., 3., 32., 29., 0x242f33);
            r(3., -4., 26., 31., 0x455454);
            r(5., -8., 20., 24., 0x647371);
            r(6., -9., 17., 6., 0xa2ab90);
            r(17., 2., 11., 4., 0x3f5844);
            r(19., 1., 8., 3., 0x798941);
            r(1., 19., 11., 9., 0x708077);
        }
        b'o' | b'k' => {
            r(1., 6., 31., 26., 0x2b3d3b);
            r(2., 3., 27., 23., 0x536360);
            r(5., 0., 21., 18., 0x849185);
            r(6., 0., 18., 4., 0xaab4a0);
            r(18., 16., 12., 11., 0x687472);
            r(19., 16., 10., 2., 0x9daba2);
        }
        _ => return false,
    }
    super::draw_wood_damage(x, y, 32., b.obstacle_hp(p), b.board.obstacle_max_hp(p));
    true
}

fn lamp_site(mask: [bool; 4], left: u8, right: u8) -> bool {
    mask == [false, true, false, true] && [left, right].iter().all(|&c| matches!(c, b'H' | b'J'))
}
fn crown_alpha(d: f32) -> f32 {
    let u = ((d - 0.72) / 0.55).clamp(0., 1.);
    0.09 + 0.91 * u * u * (3. - 2. * u)
}
#[test]
fn survival_lamp_and_canopy() {
    for m in 0..16 {
        let mask = [1, 2, 4, 8].map(|b| m & b != 0);
        assert_eq!(lamp_site(mask, b'H', b'J'), m == 10);
        assert!(!lamp_site(mask, b'd', b'H') && !lamp_site(mask, b'H', b'G'));
    }
    for k in 0..3 {
        assert!((0..10).any(|x| size(ivec2(x, 0)) == k));
    }
    assert!(crown_alpha(0.) < 0.1 && crown_alpha(2.) == 1.);
    for i in 0..200 {
        let d = i as f32 / 100.;
        assert!(crown_alpha(d) <= crown_alpha(d + 0.01));
    }
}
fn size(t: IVec2) -> i32 {
    (t.x * 13 + t.y * 17 + t.x * t.y).rem_euclid(3)
}
pub fn canopy(snow:bool,t: IVec2, people: &[Vec2]) {
    let k = size(t);
    let tx = t.x as f32 * 32.;
    let ty = t.y as f32 * 32.;
    let base = crate::editor::board::center(t);
    let trunk_center = vec2(tx + 16., ty + 4.);
    let crown = base - Vec2::Y * if k == 0 { 8. } else if k == 1 { 32. } else { 53. };
    let d = people
        .iter()
        .map(|p| {
            let body = *p - Vec2::Y * 14.;
            let d_trunk = ((body - trunk_center) / vec2(22., 28.)).length();
            let d_crown = ((body - crown) / vec2(
                if k == 0 { 24. } else { 39. },
                if k == 0 { 28. } else if k == 1 { 45. } else { 63. },
            ))
            .length();
            d_trunk.min(d_crown)
        })
        .fold(2., f32::min);
    let alpha = crown_alpha(d);

    let faded = alpha < 0.96;
    let rgba = |c: u32, a: f32| {
        let mut col = rgb(c);
        col.a = a;
        col
    };
    if k == 0 {
        // Upper sapling trunk + layered foliage with smooth 2.5D transparency when behind tree.
        draw_rectangle(tx + 11., ty + 9., 10., 13., rgba(0x543937, alpha));
        draw_rectangle(tx + 13., ty + 14., 4., 8., rgba(0xab7445, alpha));
        for (u, v, w) in [
            (0., 8., 32.),
            (3., -2., 26.),
            (7., -12., 18.),
            (11., -18., 10.),
        ] {
            let (outer, mid, hi) = if snow {
                (0x557682, 0x99bdc6, 0xedf2e8)
            } else {
                (
                    0x132f2b,
                    0x215443,
                    if (t.x + t.y) % 4 == 0 { 0x849744 } else { 0x43845a },
                )
            };
            draw_rectangle(tx + u, ty + v, w, 12., rgba(outer, alpha));
            draw_rectangle(tx + u + 2., ty + v, w - 4., 9., rgba(mid, alpha));
            draw_rectangle(tx + u + 3., ty + v, w - 7., 4., rgba(hi, alpha));
            draw_rectangle(tx + u + 5., ty + v, 4., 2., rgba(if snow { 0xf4f4e4 } else { 0x9ec46b }, alpha));
        }
        return;
    }
    // 2.5D upper trunk rendered in the same alpha pass as foliage so walking behind trunk fades seamlessly.
    for (u, v, w, h, c) in [
        (10., -15., 13., 37., 0x402825),
        (12., -13., 8., 35., 0x815237),
        (13., 3., 2., 19., 0xbc8051),
        (17., 12., 2., 10., 0x53352a),
        (7., 9., 4., 9., 0x5e392e),
        (5., 6., 4., 6., 0x997352),
        (21., 0., 5., 10., 0x694438),
    ] {
        draw_rectangle(tx + u, ty + v, w, h, rgba(c, alpha));
    }
    for layer in 0..(k + 2) {
        let y = crown.y + 18. - layer as f32 * 17.;
        let w = if layer == 0 {
            26.
        } else {
            35. - layer as f32 * 5.
        };
        let step_w = (w / 4.).ceil();
        for i in -3i32..=3 {
            let x = (crown.x + i as f32 * w / 4.).floor();
            let v = (y + (i * i) as f32 * 1.2 + ((i + t.x + layer).rem_euclid(3) * 3) as f32).floor();
            // Non-overlapping horizontal/vertical strips prevent alpha compounding into muddy blocks.
            let body_col = if snow {
                0x7196a0
            } else if layer == 0 {
                0x173a32
            } else {
                0x225342
            };
            let mid_col = if snow {
                0xbdd8dc
            } else if k == 1 {
                0x5e8a42
            } else {
                0x3f7b52
            };
            let hi_col = if snow { 0xf4f4e4 } else { 0x9ab35d };
            let mut body = rgb(body_col);
            body.a = alpha;
            let mut mid = rgb(mid_col);
            mid.a = alpha;
            let mut hi = rgb(hi_col);
            hi.a = alpha;
            if faded {
                // Crisp flattened canopy bands when semi-transparent.
                draw_rectangle(x, v - 4., step_w, 4., hi);
                draw_rectangle(x, v, step_w, 8., mid);
                draw_rectangle(x, v + 8., step_w, 9., body);
            } else {
                let mut shade = rgb(0x112f2b);
                shade.a = alpha;
                draw_rectangle(x, v - 6., step_w + 1., 3., hi);
                draw_rectangle(x, v - 3., step_w + 1., 6., mid);
                draw_rectangle(x, v + 3., step_w + 1., 14., body);
                draw_rectangle(x, v + 17., step_w + 1., 5., shade);
            }
        }
    }
}
pub fn shallow_wake(pos: Vec2, time: f32) {
    let phase = (time * 1.5).fract();
    for f in [phase, (phase + 0.5).fract()] {
        draw_ellipse_lines(
            pos.x,
            pos.y - 4.0,
            7.0 + f * 6.5,
            2.0 + f * 2.0,
            0.,
            1.1,
            Color::new(0.74, 0.96, 0.95, 0.65 * (1. - f)),
        );
    }
    for i in 0..4 {
        let t = (phase + i as f32 / 4.).fract();
        draw_rectangle(
            pos.x + if i % 2 == 0 { 7. + t * 3.5 } else { -8. - t * 3.5 },
            pos.y - 4.5 - (t * 3.14).sin() * 3.0,
            1.5,
            1.5,
            Color::new(0.84, 1.0, 0.98, 0.65 * (1. - t)),
        );
    }
}
pub fn wake(pos: Vec2, time: f32) {
    let phase = (time * 1.7).fract();
    for f in [phase, (phase + 0.5).fract()] {
        draw_ellipse_lines(
            pos.x,
            pos.y - 10.,
            10. + f * 10.,
            3. + f * 3.,
            0.,
            1.5,
            Color::new(0.67, 0.97, 0.98, 1. - f),
        );
    }
    for i in 0..6 {
        let t = (phase + i as f32 / 6.).fract();
        draw_rectangle(
            pos.x
                + if i % 2 == 0 {
                    10. + t * 5.
                } else {
                    -11. - t * 5.
                },
            pos.y - 10. - (t * 3.14).sin() * 6.,
            2.,
            2.,
            Color::new(0.8, 1., 1., 1. - t),
        );
    }
}

// The six fixed pylons are physical cells. Cables cast no ground collision.
pub fn ski_cables(){
    let towers=[(153,256),(145,272),(174,304),(173,336),(170,352),(185,368)];
    for w in towers.windows(2){
        let top=|(x,y):(i32,i32)|vec2(x as f32*32.+16.,y as f32*32.-29.);
        let a=top(w[0]);let z=top(w[1]);
        for dx in [-14.,14.]{
            let p=|u:f32|a.lerp(z,u)+vec2(dx,34.*u*(1.-u));
            for j in 0..10{
                let q=p(j as f32*0.1);let r=p((j+1)as f32*0.1);
                draw_line(q.x,q.y,r.x,r.y,1.4,Color::new(0.12,0.18,0.25,0.7));
            }
        }
    }
}
