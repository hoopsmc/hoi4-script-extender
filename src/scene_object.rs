//! A mod owns the lifetime of a scripted map entity. Follow its numeric id
//! only within the current single-player world. Never create a replacement
//! when a mod removes it, and never retain a usable pointer across callbacks.
use super::scene_path::{Actor, Scene};
use super::{Host, View};
use crate::build_table::{Code, code};
use crate::memory::{self, read};
use crate::{flags, hour, log};

#[path = "object_glide.rs"]
mod glide;
pub(super) use glide::{after_hour, frame};

const MANAGER: usize = 0x408;
const MANAGER_TABLE: usize = 0x2ca0418;
const ENTITY_TABLE: usize = 0x2cc6498;
const TERRAIN: usize = 0x36f46d0;
const IMAGE: &str = "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1";
// The position and yaw stores are inline on this build. These two signatures
// check the saved fields and are never function pointers.
const POSITION_FIELDS: Code = code(0x10fd5e2, 0xd071_4a63_f919_2d02);
const YAW_FIELD: Code = code(0x10fd67c, 0x20f3_2ca5_db07_57dc);
const SET_TRANSFORM: Code = code(0x2357150, 0x53bc_c963_c362_5036);
const ROTATE: Code = code(0xa4c0b0, 0x1503_c965_8c55_df2a);
const SHAPE: [Code; 11] = [
    code(0xa4b620, 0x6d9a_390b_2216_666b),  // id lookup
    code(0xa4ae90, 0x0c58_4582_2662_f842),  // saved id list
    code(0xa4a500, 0x7246_8da1_b697_dd1f),  // saved entity fields
    code(0x842840, 0x60d3_e0d8_0296_fbf8),  // terrain height
    code(0xa4a900, 0xf39c_e836_a900_b61b),  // visual update
    code(0x73231d, 0xcf02_cf8e_5a9f_0a33),  // script manager in the campaign
    code(0x10fd61a, 0x0fa9_7b07_f6df_94fa), // terrain call and lift
    code(0x10fd62a, 0xc5b9_7f11_dad0_9281), // displayed height
    code(0xa4a9b0, 0x1d62_1d83_8670_c0d4),  // model orientation and instance
    code(0x2357201, 0x713d_edbd_1cf0_4106), // attached model
    code(0x235744d, 0xc76d_9641_ca1c_7b05), // model size
];
const UNIT: f64 = 100_000.;
type Rotate = unsafe extern "system" fn(*mut Mat, f32, f32, f32);
type Transform = unsafe extern "system" fn(usize, *const Mat);
type TerrainHeight = unsafe extern "system" fn(usize, f32, f32) -> f32;
#[repr(C, align(16))]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Mat(pub(super) [[f32; 4]; 4]);

pub(super) struct Native {
    map: usize,
    rotate: Rotate,
    apply: Transform,
    height: TerrainHeight,
}

// The native height sampler reads four clamped texels, using signed
// 32-bit byte offsets. A detached height map must stop both kinds of flight.
fn height_map(map: usize) -> Option<()> {
    let grid = read::<usize>(map.checked_add(0x178)?).filter(|v| *v != 0)?;
    let [width, height, step] = read::<[i32; 3]>(grid.checked_add(8)?)?;
    let pitch = read::<i32>(grid.checked_add(0x1c)?)?;
    let data = read::<usize>(grid.checked_add(0x28)?).filter(|v| *v != 0)?;
    if !(1..=65536).contains(&width)
        || !(1..=65536).contains(&height)
        || step <= 0
        || pitch < width.checked_mul(step)?
    {
        return None;
    }
    let last = (height - 1)
        .checked_mul(pitch)?
        .checked_add((width - 1).checked_mul(step)?)?;
    read::<u8>(data)?;
    read::<u8>(data.checked_add(last as usize)?)?;
    Some(())
}

pub(super) fn compatible(host: &Host) -> bool {
    let base = host.base;
    base != 0
        && host.build.sha256 == IMAGE
        && host.places.sha256 == IMAGE
        && SHAPE
            .iter()
            .chain([POSITION_FIELDS, YAW_FIELD, SET_TRANSFORM, ROTATE].iter())
            .all(|place| memory::in_image_code(base, base + place.rva) && hour::stands(base, place))
        && read::<usize>(base + MANAGER_TABLE + 16) == Some(base + SHAPE[1].rva)
        && read::<usize>(base + ENTITY_TABLE + 16) == Some(base + SHAPE[2].rva)
}

impl Native {
    pub(super) fn ground(&self, x: f32, z: f32) -> f32 {
        unsafe { (self.height)(self.map, x, z) }
    }

    pub(super) unsafe fn transform(&self, instance: usize, matrix: &Mat) {
        unsafe { (self.apply)(instance, matrix) }
    }
}

pub(super) fn checked(host: &Host, view: View) -> Result<Native, &'static str> {
    let base = host.base;
    if !compatible(host) || read::<usize>(base + TERRAIN) != Some(view.map) {
        return Err("entity renderer or terrain changed");
    }
    height_map(view.map).ok_or("entity height map unavailable")?;
    // The host and the three function signatures belong to this exact image.
    unsafe {
        Ok(Native {
            map: view.map,
            rotate: std::mem::transmute::<usize, Rotate>(base + ROTATE.rva),
            apply: std::mem::transmute::<usize, Transform>(base + SET_TRANSFORM.rva),
            height: std::mem::transmute::<usize, TerrainHeight>(base + SHAPE[3].rva),
        })
    }
}

// Never ask the engine for a non-existent id. Its lookup assumes there
// is an object in the returned slot. Check the bounds and the exact key.
fn lookup(table: usize, count: i32, id: u32) -> Option<usize> {
    if table == 0
        || id == 0
        || !(1..=200_000).contains(&count)
        || table.checked_add(count as usize * 16).is_none()
    {
        return None;
    }
    let (mut lo, mut hi) = (0, count as usize);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let pos = table.checked_add(mid * 16)?;
        match read::<u32>(pos)?.cmp(&id) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => {
                return read::<usize>(pos.checked_add(8)?).filter(|p| *p != 0);
            }
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entity {
    object: usize,
    instance: usize,
    model: usize,
    graphics: usize,
}

const TICK: &str = "entity lookup during hour";
const ABSENT: &str = "entity lookup found no matching id";
const DETACHED: &str = "entity instance not attached";

// create_entity and the movement effects pass the low 32 bits of the
// evaluated fixed-point value to the manager. The object stores that
// same unsigned key. Flag names and route files keep the script number.
fn entity_key(id: u32) -> u32 {
    id.wrapping_mul(UNIT as u32)
}

fn resolve_id(entries: usize, count: i32, id: u32, table: usize) -> Result<Entity, &'static str> {
    let key = entity_key(id);
    if key == 0 {
        return Err("invalid scripted entity id");
    }
    let object = lookup(entries, count, key).ok_or(ABSENT)?;
    Entity::resolve(object, key, table)
}

fn find(host: &Host, view: View, id: u32) -> Result<(Entity, Native), &'static str> {
    if hour::running() {
        return Err(TICK);
    }
    if hour::loading() || hour::paint_campaign() != Some((view.campaign, true)) {
        return Err("entity campaign changed");
    }
    if host.view() != Some(view) || !host.attached() {
        return Err("entity view changed");
    }
    let native = checked(host, view)?;
    let game = read::<usize>(host.base + host.build.game_state)
        .filter(|&p| p != 0)
        .ok_or("entity campaign unavailable")?;
    let owner = game
        .checked_add(MANAGER)
        .and_then(read::<usize>)
        .filter(|&p| p != 0 && read::<usize>(p) == Some(host.base + MANAGER_TABLE))
        .ok_or("entity manager table mismatch")?;
    let entries = owner
        .checked_add(0x10)
        .and_then(read)
        .ok_or("unreadable entity list")?;
    let count = owner
        .checked_add(0x1c)
        .and_then(read)
        .ok_or("unreadable entity count")?;
    let entity = resolve_id(entries, count, id, host.base + ENTITY_TABLE)?;
    Ok((entity, native))
}

impl Entity {
    // The transform setter also follows the model and graphics pointers.
    // Checking only the first 64 bytes accepts a detached or half-built instance.
    fn resolve(object: usize, id: u32, table: usize) -> Result<Self, &'static str> {
        if !memory::writable(object, 0x98)
            || read::<usize>(object) != Some(table)
            || read::<u32>(object + 8) != Some(id)
        {
            return Err("entity table or id mismatch");
        }
        let instance = read::<usize>(object + 0x90)
            .filter(|p| *p != 0)
            .ok_or(DETACHED)?;
        if !memory::writable(instance, 0xd0) || read::<usize>(instance + 0x98) != Some(0) {
            return Err("invalid or parented entity instance");
        }
        let model = read::<usize>(instance + 0x40).ok_or("unreadable entity model")?;
        let graphics = read::<usize>(instance + 0x50).ok_or("unreadable entity graphics")?;
        if model == 0
            || !model
                .checked_add(0x1a0)
                .and_then(read::<f32>)
                .is_some_and(f32::is_finite)
            || !memory::writable(graphics, 0x61)
        {
            return Err("invalid entity model or graphics");
        }
        Ok(Self {
            object,
            instance,
            model,
            graphics,
        })
    }

    fn size(self) -> Option<f32> {
        let scale = read::<i64>(self.object + 0x58)?;
        let visible = read::<f32>(self.object + 0x54)?;
        ((0. ..=1.).contains(&visible) && (0..=100_000_000_000).contains(&scale))
            .then_some(scale as f32 / UNIT as f32 * visible)
    }

    fn draw(
        self,
        native: &Native,
        position: [f32; 3],
        yaw: f32,
        size: f32,
    ) -> Result<(), &'static str> {
        let mut transform = Mat([[0.; 4]; 4]);
        // Do not call the general refresh here. It replays the named clip.
        unsafe { (native.rotate)(&mut transform, yaw, 0., 0.) };
        for row in &mut transform.0[..3] {
            for value in row {
                *value *= size;
            }
        }
        transform.0[3] = [position[0], position[1], position[2], 1.];
        if !transform.0.iter().flatten().all(|v| v.is_finite()) {
            return Err("invalid visual transform");
        }
        unsafe { (native.apply)(self.instance, &transform) };
        if read::<Mat>(self.instance) != Some(transform) {
            return Err("object transform mismatch");
        }
        Ok(())
    }
}

fn fixed(v: f32) -> i64 {
    (f64::from(v) * UNIT).round() as i64
}

// Every actor keeps its own identity, heading correction and arrival state.
// The path, state grid and captions stay shared even for long sequences.
pub(super) struct Cast(Vec<Rider>);

impl Cast {
    pub(super) fn new(route: &Scene) -> Self {
        let mut riders = Vec::new();
        if route.carry.is_some() {
            riders.push(Rider::default());
            riders.extend(route.actors.iter().map(|actor| Rider {
                actor: Some(*actor),
                ..Rider::default()
            }));
        }
        Self(riders)
    }

    pub(super) fn place(
        &mut self,
        host: &Host,
        view: View,
        route: &Scene,
        ms: u32,
        trace: bool,
    ) -> Result<(), &'static str> {
        for rider in &mut self.0 {
            rider.place(host, view, route, ms, trace)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Rider {
    actor: Option<Actor>,
    arrived: bool,
    // Comparison only. Re-resolve the id after *every* script effect.
    identity: Option<Entity>,
    offset: Option<f32>,
    last: Option<(i64, i64, i64)>,
}

impl Rider {
    // Wait only before taking input or pausing. Once a scene has started,
    // any removal or replacement must stop it before another native call.
    pub(super) fn pending(
        host: &Host,
        view: View,
        route: &Scene,
    ) -> Result<Option<&'static str>, &'static str> {
        let Some(id) = route.carry else {
            return Ok(None);
        };
        match find(host, view, id as u32) {
            Ok(_) => Ok(None),
            Err(why @ (TICK | ABSENT | DETACHED)) => Ok(Some(why)),
            Err(why) => Err(why),
        }
    }

    pub(super) fn place(
        &mut self,
        host: &Host,
        view: View,
        route: &Scene,
        ms: u32,
        trace: bool,
    ) -> Result<(), &'static str> {
        let Some(id) = self.actor.map(|a| a.id).or(route.carry).filter(|_| !self.arrived) else {
            return Ok(());
        };
        let (entity, native) = find(host, view, id as u32)?;
        if self.identity.is_none() {
            glide::forget(id as u32);
        }
        // A mesh can be authored with its nose along any axis. Read the
        // correction once per trip. Saved yaw already includes the last turn.
        self.offset.get_or_insert_with(|| {
            let key = format!("hse_object_yaw_{id}");
            flags::global(host.base, &host.build)
                .iter()
                .find(|f| f.name.as_ref() == key)
                .map_or(0., |f| f32::from(f.value % 360).to_radians())
        });
        self.advance(entity, &native, route, ms, [view.width, view.height], trace)
    }

    fn advance(
        &mut self,
        entity: Entity,
        native: &Native,
        route: &Scene,
        ms: u32,
        bounds: [u32; 2],
        trace: bool,
    ) -> Result<(), &'static str> {
        let Some(id) = self.actor.map(|a| a.id).or(route.carry).filter(|_| !self.arrived) else {
            return Ok(());
        };
        if *self.identity.get_or_insert(entity) != entity {
            return Err("scripted entity replaced");
        }
        let (mut p, heading) = route.motion(ms).ok_or("missing object path")?;
        if let Some(actor) = self.actor {
            p.x = (p.x + actor.dx as f32).rem_euclid(bounds[0] as f32);
            p.z += actor.dz as f32;
        }
        if !(0. ..bounds[0] as f32).contains(&p.x) || !(0. ..bounds[1] as f32).contains(&p.z) {
            return Err("object outside map");
        }
        let Entity {
            object, instance, ..
        } = entity;
        let (x, z) = (fixed(p.x), fixed(p.z));
        let current = read::<i64>(object + 0x60).ok_or("missing orientation")?;
        let yaw = heading.map_or(current, |angle| {
            fixed(angle + self.offset.unwrap_or_default())
        });
        let lift = read::<i64>(object + 0x40).ok_or("missing entity height")?;
        let size = entity.size().ok_or("invalid scripted entity size")?;
        if !(-1_000_000_000..=1_000_000_000).contains(&lift) {
            return Err("invalid scripted entity height");
        }
        self.arrived = ms >= route.end_of_travel();
        if !self.arrived
            && self.last == Some((x, z, yaw))
            && read::<[i64; 2]>(object + 0x30) == Some([x, z])
            && current == yaw
        {
            return Ok(());
        }
        // Use the same fixed-point rounding as the saved object and the
        // engine's water-aware height sampler. No clip refresh on each frame.
        let world_x = x as f32 / UNIT as f32;
        let world_z = z as f32 / UNIT as f32;
        let height =
            unsafe { (native.height)(native.map, world_x, world_z) } + lift as f32 / UNIT as f32;
        if !height.is_finite()
            || !memory::writable(object, 0x98)
            || read::<usize>(object + 0x90) != Some(instance)
        {
            return Err("invalid scripted entity placement");
        }
        // Entity::resolve and checked() validated this exact object and
        // layout. Preserve lift, visibility, scale and the running animation.
        unsafe {
            ((object + 0x30) as *mut [i64; 2]).write_unaligned([x, z]);
            ((object + 0x50) as *mut f32).write_unaligned(height);
            ((object + 0x60) as *mut i64).write_unaligned(yaw);
        }
        if read::<[i64; 3]>(object + 0x30) != Some([x, z, lift])
            || read::<f32>(object + 0x50) != Some(height)
            || read::<i64>(object + 0x60) != Some(yaw)
            || read::<usize>(object + 0x90) != Some(instance)
        {
            return Err("object placement mismatch");
        }
        entity.draw(native, [p.x, height, p.z], yaw as f32 / UNIT as f32, size)?;
        if trace {
            log::line(&format!(
                "scene object {} {id} {ms} {:.3} {:.3} {height:.3} {yaw} {size:.3}",
                route.name, p.x, p.z
            ));
        }
        self.last = Some((x, z, yaw));
        Ok(())
    }
}

#[cfg(test)]
#[path = "scene_object_tests.rs"]
mod tests;
