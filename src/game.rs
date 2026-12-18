use std::f32::consts::{FRAC_PI_2, TAU};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};

use crate::mesh_gen::MeshKind;

const MAX_PROJECTILES: usize = 24;
const MAX_PARTICLES: usize = 32;

/// Push constant / per-draw data shared by both Vulkan 1.1 Multiview (Quest 3S) and Desktop wgpu.
/// Strictly 112 bytes (within Vulkan 1.1's guaranteed 128-byte push constant limit).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct DrawPush {
    pub model: [[f32; 4]; 4],
    pub base_color: [f32; 4],
    /// rgb = emissive glow, a = ink contour thickness (0..0.6)
    pub emissive_ink: [f32; 4],
    /// x = washi paper grain (0..1), y = anime white hit flash (0..1), z/w = padding
    pub extra: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct DrawItem {
    pub mesh: MeshKind,
    pub push: DrawPush,
}

impl DrawItem {
    fn new(
        mesh: MeshKind,
        translation: Vec3,
        rotation: Quat,
        scale: Vec3,
        color: [f32; 3],
        emissive: [f32; 3],
        ink: f32,
        grain: f32,
        hit_flash: f32,
    ) -> Self {
        let model = Mat4::from_scale_rotation_translation(scale, rotation, translation);
        Self {
            mesh,
            push: DrawPush {
                model: model.to_cols_array_2d(),
                base_color: [color[0], color[1], color[2], 1.0],
                emissive_ink: [emissive[0], emissive[1], emissive[2], ink],
                extra: [grain, hit_flash, 0.0, 0.0],
            },
        }
    }
}

/// The five medieval wand magic elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MagicElement {
    #[default]
    Wind,
    Fire,
    Water,
    Dark,
    Health,
}

impl MagicElement {
    pub const ALL: [MagicElement; 5] = [
        MagicElement::Wind,
        MagicElement::Fire,
        MagicElement::Water,
        MagicElement::Dark,
        MagicElement::Health,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Wind => 0,
            Self::Fire => 1,
            Self::Water => 2,
            Self::Dark => 3,
            Self::Health => 4,
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    #[allow(dead_code)]
    pub fn name(self) -> &'static str {
        match self {
            Self::Wind => "Wind (Kaze)",
            Self::Fire => "Fire (Hi)",
            Self::Water => "Water (Mizu)",
            Self::Dark => "Dark (Yami)",
            Self::Health => "Health (Iyashi)",
        }
    }

    pub fn color(self) -> [f32; 3] {
        match self {
            Self::Wind => [0.42, 0.92, 0.68],
            Self::Fire => [0.98, 0.36, 0.16],
            Self::Water => [0.24, 0.68, 0.98],
            Self::Dark => [0.48, 0.22, 0.78],
            Self::Health => [1.0, 0.66, 0.78],
        }
    }

    pub fn emissive(self) -> [f32; 3] {
        match self {
            Self::Wind => [0.16, 0.48, 0.28],
            Self::Fire => [0.78, 0.24, 0.04],
            Self::Water => [0.08, 0.34, 0.72],
            Self::Dark => [0.34, 0.06, 0.62],
            Self::Health => [0.68, 0.32, 0.42],
        }
    }

    pub fn mana_cost(self) -> f32 {
        match self {
            Self::Wind => 6.0,
            Self::Fire => 14.0,
            Self::Water => 10.0,
            Self::Dark => 16.0,
            Self::Health => 18.0,
        }
    }

    pub fn cooldown(self) -> f32 {
        match self {
            Self::Wind => 0.22,
            Self::Fire => 0.50,
            Self::Water => 0.30,
            Self::Dark => 0.55,
            Self::Health => 0.75,
        }
    }

    pub fn base_power(self) -> f32 {
        match self {
            Self::Wind => 12.0,
            Self::Fire => 34.0,
            Self::Water => 22.0,
            Self::Dark => 30.0,
            Self::Health => 28.0,
        }
    }

    pub fn speed(self) -> f32 {
        match self {
            Self::Wind => 20.0,
            Self::Fire => 13.5,
            Self::Water => 16.5,
            Self::Dark => 11.5,
            Self::Health => 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum EnemyKind {
    ForestGolem,
    EmberKnight,
    TideSlime,
    ShadowWisp,
}

impl EnemyKind {
    pub const ALL: [EnemyKind; 4] = [
        EnemyKind::ForestGolem,
        EnemyKind::EmberKnight,
        EnemyKind::TideSlime,
        EnemyKind::ShadowWisp,
    ];

    pub fn weak_to(self) -> MagicElement {
        match self {
            Self::ForestGolem => MagicElement::Fire,
            Self::EmberKnight => MagicElement::Water,
            Self::TideSlime => MagicElement::Wind,
            Self::ShadowWisp => MagicElement::Dark,
        }
    }

    pub fn body_color(self) -> [f32; 3] {
        match self {
            Self::ForestGolem => [0.42, 0.66, 0.36],
            Self::EmberKnight => [0.84, 0.34, 0.24],
            Self::TideSlime => [0.32, 0.68, 0.86],
            Self::ShadowWisp => [0.38, 0.24, 0.56],
        }
    }

    pub fn accent_color(self) -> [f32; 3] {
        match self {
            Self::ForestGolem => [0.76, 0.62, 0.38],
            Self::EmberKnight => [0.95, 0.78, 0.32],
            Self::TideSlime => [0.86, 0.96, 1.0],
            Self::ShadowWisp => [0.92, 0.42, 0.82],
        }
    }

    pub fn base_hp(self) -> f32 {
        match self {
            Self::ForestGolem => 75.0,
            Self::EmberKnight => 90.0,
            Self::TideSlime => 55.0,
            Self::ShadowWisp => 65.0,
        }
    }

    pub fn move_speed(self) -> f32 {
        match self {
            Self::ForestGolem => 0.75,
            Self::EmberKnight => 1.05,
            Self::TideSlime => 1.25,
            Self::ShadowWisp => 1.45,
        }
    }
}

/// Platform-agnostic pose (position + orientation in world space).
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
        }
    }
}

/// Unified per-frame input provided by Quest 3S OpenXR controllers or Desktop preview.
#[derive(Clone, Copy, Debug, Default)]
pub struct InputState {
    pub right_wand_pose: Pose,
    pub right_wand_tracked: bool,
    pub left_grimoire_pose: Pose,
    pub left_grimoire_tracked: bool,
    pub head_forward_xz: Vec3,
    pub head_right_xz: Vec3,
    pub move_stick: Vec2,
    pub cast_pressed: bool,
    pub empower_held: bool,
    pub next_element: bool,
    pub prev_element: bool,
    pub quick_heal: bool,
    pub reset_wave: bool,
}

/// Haptic feedback request returned from `GameWorld::update` to Quest 3S controllers.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default)]
pub struct HapticRequest {
    pub amplitude: f32,
    pub duration_ms: i64,
}

pub struct PlayerStats {
    pub hp: f32,
    pub max_hp: f32,
    pub mp: f32,
    pub max_mp: f32,
    pub level: u32,
    pub xp: u32,
    pub xp_to_next: u32,
    pub score: u32,
    pub wave: u32,
    pub active_element: MagicElement,
    pub cast_cooldown: f32,
    pub empower_charge: f32,
    pub wand_recoil: f32,
}

impl Default for PlayerStats {
    fn default() -> Self {
        Self {
            hp: 100.0,
            max_hp: 100.0,
            mp: 100.0,
            max_mp: 100.0,
            level: 1,
            xp: 0,
            xp_to_next: 100,
            score: 0,
            wave: 1,
            active_element: MagicElement::Wind,
            cast_cooldown: 0.0,
            empower_charge: 0.0,
            wand_recoil: 0.0,
        }
    }
}

impl PlayerStats {
    fn spell_power_scale(&self) -> f32 {
        1.0 + (self.level.saturating_sub(1) as f32) * 0.15
    }

    fn grant_xp(&mut self, amount: u32) {
        self.xp += amount;
        while self.xp >= self.xp_to_next {
            self.xp -= self.xp_to_next;
            self.level += 1;
            self.max_hp += 15.0;
            self.hp = self.max_hp;
            self.max_mp += 12.0;
            self.mp = self.max_mp;
            self.xp_to_next = (self.xp_to_next as f32 * 1.35) as u32;
        }
    }
}

struct PaperEnemy {
    kind: EnemyKind,
    pos: Vec3,
    hp: f32,
    max_hp: f32,
    weak_to: MagicElement,
    hit_flash: f32,
    slow_timer: f32,
    bob_phase: f32,
    attack_cooldown: f32,
    xp_reward: u32,
}

struct SpellProjectile {
    element: MagicElement,
    pos: Vec3,
    rot: Quat,
    vel: Vec3,
    scale: f32,
    damage: f32,
    radius: f32,
    splash_radius: f32,
    lifetime: f32,
    spin_speed: f32,
    gravity: f32,
    homing: f32,
    knockback: f32,
}

struct PaperParticle {
    pos: Vec3,
    rot: Quat,
    vel: Vec3,
    ang_vel: Vec3,
    color: [f32; 3],
    emissive: [f32; 3],
    lifetime: f32,
    max_lifetime: f32,
}

struct HealingPetal {
    center: Vec3,
    angle: f32,
    radius: f32,
    y: f32,
    rise_speed: f32,
    lifetime: f32,
    is_gold: bool,
}

pub struct GameWorld {
    pub time: f32,
    /// Player locomotion offset in world XZ (added to OpenXR Stage pose!).
    pub player_offset: Vec3,
    pub stats: PlayerStats,
    enemies: Vec<PaperEnemy>,
    projectiles: Vec<SpellProjectile>,
    particles: Vec<PaperParticle>,
    petals: Vec<HealingPetal>,
    wave_respawn_timer: f32,
    last_right_wand: Pose,
    last_left_grimoire: Pose,
    show_right_wand: bool,
    show_left_grimoire: bool,
    pub draw_list: Vec<DrawItem>,
}

impl GameWorld {
    pub const SUN_DIR: Vec4 = Vec4::new(0.45, 0.82, 0.35, 0.0);
    pub const SKY_CLEAR: [f32; 4] = [0.68, 0.84, 0.96, 1.0];

    pub fn new() -> Self {
        let mut world = Self {
            time: 0.0,
            player_offset: Vec3::ZERO,
            stats: PlayerStats::default(),
            enemies: Vec::with_capacity(12),
            projectiles: Vec::with_capacity(MAX_PROJECTILES),
            particles: Vec::with_capacity(MAX_PARTICLES),
            petals: Vec::with_capacity(16),
            wave_respawn_timer: 0.0,
            last_right_wand: Pose {
                pos: Vec3::new(0.28, 1.15, -0.45),
                rot: Quat::IDENTITY,
            },
            last_left_grimoire: Pose {
                pos: Vec3::new(-0.30, 1.10, -0.45),
                rot: Quat::IDENTITY,
            },
            show_right_wand: true,
            show_left_grimoire: true,
            draw_list: Vec::with_capacity(256),
        };
        world.spawn_wave(1);
        world
    }

    fn spawn_wave(&mut self, wave: u32) {
        self.enemies.clear();
        let count = (3 + wave.min(5)) as usize;
        let hp_scale = 1.0 + (wave.saturating_sub(1) as f32) * 0.2;
        for i in 0..count {
            let kind = EnemyKind::ALL[(i + wave as usize) % EnemyKind::ALL.len()];
            let arc = if count > 1 {
                i as f32 / (count - 1) as f32
            } else {
                0.5
            };
            let angle = -FRAC_PI_2 - 1.1 + arc * 2.2;
            let dist = 8.5 + (i % 3) as f32 * 2.0;
            let max_hp = kind.base_hp() * hp_scale;
            self.enemies.push(PaperEnemy {
                kind,
                pos: Vec3::new(angle.cos() * dist, 0.62, angle.sin() * dist),
                hp: max_hp,
                max_hp,
                weak_to: kind.weak_to(),
                hit_flash: 0.0,
                slow_timer: 0.0,
                bob_phase: (i as f32 / count as f32) * TAU,
                attack_cooldown: 1.5,
                xp_reward: 30 + wave * 8,
            });
        }
    }

    pub fn update(&mut self, dt: f32, input: &InputState) -> Option<HapticRequest> {
        let dt = dt.clamp(0.0001, 0.05);
        self.time += dt;
        let mut haptic: Option<HapticRequest> = None;

        // Track wand & grimoire poses
        self.show_right_wand = input.right_wand_tracked;
        self.show_left_grimoire = input.left_grimoire_tracked;
        if input.right_wand_tracked {
            self.last_right_wand = input.right_wand_pose;
        }
        if input.left_grimoire_tracked {
            self.last_left_grimoire = input.left_grimoire_pose;
        }

        // Player locomotion inside medieval courtyard walls
        if input.move_stick.length_squared() > 0.02 {
            let fwd = input.head_forward_xz.normalize_or(Vec3::NEG_Z);
            let right = input.head_right_xz.normalize_or(Vec3::X);
            let delta = (fwd * input.move_stick.y + right * input.move_stick.x) * 4.2 * dt;
            self.player_offset += delta;
            let flat = Vec3::new(self.player_offset.x, 0.0, self.player_offset.z);
            if flat.length() > 14.0 {
                let c = flat.normalize() * 14.0;
                self.player_offset.x = c.x;
                self.player_offset.z = c.z;
            }
        }

        // Regen MP & decay timers
        self.stats.cast_cooldown = (self.stats.cast_cooldown - dt).max(0.0);
        self.stats.mp = (self.stats.mp + 14.0 * dt).min(self.stats.max_mp);
        self.stats.wand_recoil = (self.stats.wand_recoil - dt * 6.5).max(0.0);

        if input.empower_held {
            self.stats.empower_charge = (self.stats.empower_charge + dt * 1.1).min(1.0);
        } else {
            self.stats.empower_charge = (self.stats.empower_charge - dt * 2.2).max(0.0);
        }

        // Element switching
        if input.next_element {
            self.stats.active_element = self.stats.active_element.next();
            haptic = Some(HapticRequest {
                amplitude: 0.35,
                duration_ms: 35,
            });
        } else if input.prev_element {
            self.stats.active_element = self.stats.active_element.prev();
            haptic = Some(HapticRequest {
                amplitude: 0.35,
                duration_ms: 35,
            });
        }

        if input.reset_wave {
            self.stats.wave = 1;
            self.stats.hp = self.stats.max_hp;
            self.stats.mp = self.stats.max_mp;
            self.spawn_wave(1);
        }

        // Compute wand tip origin & forward direction (-Z in wand local space)
        let wand_dir = (self.last_right_wand.rot * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z);
        let wand_tip = self.last_right_wand.pos + wand_dir * 0.39;

        if input.quick_heal && self.try_cast(MagicElement::Health, wand_tip, Vec3::Y, 1.0) {
            haptic = Some(HapticRequest {
                amplitude: 0.45,
                duration_ms: 70,
            });
        }

        if input.cast_pressed {
            let mult = 1.0 + self.stats.empower_charge * 0.65;
            if self.try_cast(self.stats.active_element, wand_tip, wand_dir, mult) {
                self.stats.empower_charge = 0.0;
                haptic = Some(HapticRequest {
                    amplitude: 0.65,
                    duration_ms: 65,
                });
            }
        }

        // Update projectiles & check enemy collisions
        let mut i = 0;
        while i < self.projectiles.len() {
            self.projectiles[i].lifetime -= dt;
            if self.projectiles[i].lifetime <= 0.0 {
                self.projectiles.swap_remove(i);
                continue;
            }

            // Dark magic homing
            if self.projectiles[i].homing > 0.0 {
                let p_pos = self.projectiles[i].pos;
                let mut best_dir = None;
                let mut best_d2 = 18.0_f32 * 18.0;
                for e in &self.enemies {
                    if e.hp <= 0.0 {
                        continue;
                    }
                    let to = (e.pos + Vec3::Y * 0.35) - p_pos;
                    let d2 = to.length_squared();
                    if d2 < best_d2 && d2 > 0.001 {
                        best_d2 = d2;
                        best_dir = Some(to.normalize());
                    }
                }
                if let Some(target_dir) = best_dir {
                    let speed = self.projectiles[i].vel.length().max(1.0);
                    let cur = self.projectiles[i].vel / speed;
                    let steered = cur
                        .lerp(target_dir, (self.projectiles[i].homing * dt).min(1.0))
                        .normalize();
                    self.projectiles[i].vel = steered * speed;
                }
            }

            let grav = self.projectiles[i].gravity;
            self.projectiles[i].vel.y -= grav * dt;
            let vel = self.projectiles[i].vel;
            self.projectiles[i].pos += vel * dt;
            let spin = self.projectiles[i].spin_speed;
            self.projectiles[i].rot = self.projectiles[i].rot * Quat::from_rotation_z(spin * dt);

            let p_pos = self.projectiles[i].pos;
            let p_rad = self.projectiles[i].radius;
            let p_elem = self.projectiles[i].element;
            let p_dmg = self.projectiles[i].damage;
            let p_kb = self.projectiles[i].knockback;
            let p_splash = self.projectiles[i].splash_radius;

            let mut detonated = p_pos.y <= 0.08;
            if !detonated {
                for e in &mut self.enemies {
                    if e.hp <= 0.0 {
                        continue;
                    }
                    let center = e.pos + Vec3::Y * 0.25;
                    let hit_r = p_rad + 0.72;
                    if p_pos.distance_squared(center) <= hit_r * hit_r {
                        detonated = true;
                        let mult = if e.weak_to == p_elem { 1.65 } else { 1.0 };
                        e.hp -= p_dmg * mult;
                        e.hit_flash = 0.16;
                        if p_elem == MagicElement::Water {
                            e.slow_timer = 2.5;
                        }
                        let push = Vec3::new(e.pos.x - p_pos.x, 0.0, e.pos.z - p_pos.z)
                            .normalize_or(Vec3::NEG_Z);
                        e.pos += push * p_kb * 0.18;
                        break;
                    }
                }
            }

            if detonated {
                if p_splash > 0.0 {
                    for e in &mut self.enemies {
                        if e.hp <= 0.0 {
                            continue;
                        }
                        let dist = p_pos.distance(e.pos + Vec3::Y * 0.25);
                        if dist <= p_splash {
                            let falloff = (1.0 - dist / p_splash).clamp(0.35, 1.0);
                            let mult = if e.weak_to == p_elem { 1.5 } else { 1.0 };
                            e.hp -= p_dmg * 0.65 * falloff * mult;
                            e.hit_flash = 0.16;
                            if p_elem == MagicElement::Water {
                                e.slow_timer = 2.5;
                            }
                        }
                    }
                }
                self.spawn_burst(p_pos, p_elem.color(), p_elem.emissive(), 6, 4.8);
                haptic = Some(HapticRequest {
                    amplitude: 0.30,
                    duration_ms: 40,
                });
                self.projectiles.swap_remove(i);
            } else {
                i += 1;
            }
        }

        // Update enemies
        let mut ei = 0;
        let player_xz = Vec3::new(self.player_offset.x, 0.0, self.player_offset.z);
        while ei < self.enemies.len() {
            if self.enemies[ei].hp <= 0.0 {
                let dead = self.enemies.swap_remove(ei);
                self.spawn_burst(
                    dead.pos + Vec3::Y * 0.4,
                    dead.kind.body_color(),
                    dead.weak_to.emissive(),
                    10,
                    5.6,
                );
                self.stats.score += 100 * self.stats.wave;
                self.stats.grant_xp(dead.xp_reward);
                continue;
            }

            let e = &mut self.enemies[ei];
            e.hit_flash = (e.hit_flash - dt).max(0.0);
            e.slow_timer = (e.slow_timer - dt).max(0.0);
            let speed_mult = if e.slow_timer > 0.0 { 0.45 } else { 1.0 };
            let to_player = Vec3::new(player_xz.x - e.pos.x, 0.0, player_xz.z - e.pos.z);
            let dist = to_player.length();
            if dist > 2.6 {
                e.pos += (to_player / dist) * e.kind.move_speed() * speed_mult * dt;
            } else {
                e.attack_cooldown -= dt;
                if e.attack_cooldown <= 0.0 {
                    e.attack_cooldown = 2.0;
                    self.stats.hp = (self.stats.hp - 7.0).max(10.0);
                }
            }
            let hop = ((self.time * 4.2 + e.bob_phase).sin().abs()) * 0.16;
            e.pos.y = 0.62 + hop;
            ei += 1;
        }

        // Next wave progression
        if self.enemies.is_empty() {
            self.wave_respawn_timer += dt;
            if self.wave_respawn_timer >= 2.0 {
                self.wave_respawn_timer = 0.0;
                self.stats.wave += 1;
                self.stats.hp = (self.stats.hp + 20.0).min(self.stats.max_hp);
                self.spawn_wave(self.stats.wave);
            }
        } else {
            self.wave_respawn_timer = 0.0;
        }

        // Update paper burst particles
        let mut pi = 0;
        while pi < self.particles.len() {
            self.particles[pi].lifetime -= dt;
            if self.particles[pi].lifetime <= 0.0 {
                self.particles.swap_remove(pi);
                continue;
            }
            let p = &mut self.particles[pi];
            p.vel.y -= 6.5 * dt;
            p.vel *= (1.0 - 1.8 * dt).max(0.0);
            p.pos += p.vel * dt;
            p.rot = p.rot
                * Quat::from_euler(
                    glam::EulerRot::XYZ,
                    p.ang_vel.x * dt,
                    p.ang_vel.y * dt,
                    p.ang_vel.z * dt,
                );
            pi += 1;
        }

        // Update healing sakura/gold petals
        let mut hi = 0;
        while hi < self.petals.len() {
            self.petals[hi].lifetime -= dt;
            if self.petals[hi].lifetime <= 0.0 {
                self.petals.swap_remove(hi);
                continue;
            }
            let h = &mut self.petals[hi];
            h.angle += 2.8 * dt;
            h.y += h.rise_speed * dt;
            hi += 1;
        }

        self.rebuild_draw_list();
        haptic
    }

    fn try_cast(&mut self, element: MagicElement, origin: Vec3, dir: Vec3, power_mult: f32) -> bool {
        if self.stats.cast_cooldown > 0.0 || self.stats.mp < element.mana_cost() {
            return false;
        }
        self.stats.mp = (self.stats.mp - element.mana_cost()).max(0.0);
        self.stats.cast_cooldown = element.cooldown();
        self.stats.wand_recoil = 1.0;

        let dir = dir.normalize_or(Vec3::NEG_Z);
        let power = element.base_power() * power_mult * self.stats.spell_power_scale();

        match element {
            MagicElement::Wind => {
                if self.projectiles.len() + 3 <= MAX_PROJECTILES {
                    let right = dir.cross(Vec3::Y).normalize_or(Vec3::X);
                    for spread in [-0.14_f32, 0.0, 0.14] {
                        let bdir = (dir + right * spread).normalize();
                        self.projectiles.push(SpellProjectile {
                            element,
                            pos: origin,
                            rot: Quat::from_rotation_arc(Vec3::NEG_Z, bdir),
                            vel: bdir * element.speed(),
                            scale: 1.0,
                            damage: power,
                            radius: 0.28,
                            splash_radius: 0.0,
                            lifetime: 2.0,
                            spin_speed: 14.0,
                            gravity: 0.0,
                            homing: 0.0,
                            knockback: 3.5,
                        });
                    }
                }
            }
            MagicElement::Fire => {
                if self.projectiles.len() < MAX_PROJECTILES {
                    self.projectiles.push(SpellProjectile {
                        element,
                        pos: origin,
                        rot: Quat::IDENTITY,
                        vel: dir * element.speed() + Vec3::Y * 1.4,
                        scale: power_mult.sqrt(),
                        damage: power,
                        radius: 0.32,
                        splash_radius: 2.6,
                        lifetime: 2.8,
                        spin_speed: 6.0,
                        gravity: 4.5,
                        homing: 0.0,
                        knockback: 4.5,
                    });
                }
            }
            MagicElement::Water => {
                if self.projectiles.len() < MAX_PROJECTILES {
                    self.projectiles.push(SpellProjectile {
                        element,
                        pos: origin,
                        rot: Quat::from_rotation_arc(Vec3::Y, dir),
                        vel: dir * element.speed(),
                        scale: 1.0,
                        damage: power,
                        radius: 0.26,
                        splash_radius: 1.2,
                        lifetime: 2.5,
                        spin_speed: 11.0,
                        gravity: 1.2,
                        homing: 0.0,
                        knockback: 1.8,
                    });
                }
            }
            MagicElement::Dark => {
                if self.projectiles.len() < MAX_PROJECTILES {
                    self.projectiles.push(SpellProjectile {
                        element,
                        pos: origin,
                        rot: Quat::IDENTITY,
                        vel: dir * element.speed(),
                        scale: 1.0,
                        damage: power,
                        radius: 0.30,
                        splash_radius: 1.0,
                        lifetime: 3.8,
                        spin_speed: 8.5,
                        gravity: 0.0,
                        homing: 7.5,
                        knockback: 1.5,
                    });
                }
            }
            MagicElement::Health => {
                self.stats.hp = (self.stats.hp + power).min(self.stats.max_hp);
                let center = Vec3::new(self.player_offset.x, 0.0, self.player_offset.z);
                for i in 0..10 {
                    let angle = (i as f32 / 10.0) * TAU;
                    self.petals.push(HealingPetal {
                        center,
                        angle,
                        radius: 0.65 + (i % 3) as f32 * 0.18,
                        y: 0.2,
                        rise_speed: 0.9 + (i % 4) as f32 * 0.25,
                        lifetime: 1.25,
                        is_gold: i % 2 == 0,
                    });
                }
            }
        }

        self.spawn_burst(origin, element.color(), element.emissive(), 3, 2.4);
        true
    }

    fn spawn_burst(
        &mut self,
        origin: Vec3,
        color: [f32; 3],
        emissive: [f32; 3],
        count: usize,
        speed: f32,
    ) {
        let budget = MAX_PARTICLES.saturating_sub(self.particles.len());
        let n = count.min(budget);
        for i in 0..n {
            let fi = i as f32;
            let angle = fi * 2.39996;
            let elev = ((i % 5) as f32 / 4.0) * 0.9 + 0.15;
            let dir = Vec3::new(
                angle.cos() * (1.0 - elev * 0.4),
                elev,
                angle.sin() * (1.0 - elev * 0.4),
            )
            .normalize();
            let max_life = 0.40 + ((i * 3) % 5) as f32 * 0.08;
            self.particles.push(PaperParticle {
                pos: origin,
                rot: Quat::from_euler(glam::EulerRot::XYZ, fi, fi * 0.7, fi * 1.3),
                vel: dir * speed * (0.55 + ((i * 7) % 10) as f32 * 0.07),
                ang_vel: Vec3::new(6.0 + fi, 8.0, 5.0 - fi * 0.3),
                color,
                emissive,
                lifetime: max_life,
                max_lifetime: max_life,
            });
        }
    }

    fn rebuild_draw_list(&mut self) {
        self.draw_list.clear();
        let t = self.time;

        // --- 1. Medieval Japanese Paper-Cartoon Castle Courtyard ---
        let grass = [0.49, 0.72, 0.42];
        let floor_stone = [0.87, 0.82, 0.71];
        let castle_stone = [0.84, 0.79, 0.70];
        let dark_stone = [0.62, 0.58, 0.54];
        let roof_slate = [0.24, 0.36, 0.58];
        let timber = [0.45, 0.29, 0.18];
        let banner_red = [0.86, 0.24, 0.22];
        let banner_gold = [0.95, 0.77, 0.26];
        let pine = [0.25, 0.54, 0.36];
        let cloud_col = [0.99, 0.97, 0.92];
        let rune_col = [0.92, 0.78, 0.42];

        // Outer meadow + cobblestone courtyard
        self.draw_list.push(DrawItem::new(
            MeshKind::Cylinder,
            Vec3::new(0.0, -0.14, 0.0),
            Quat::IDENTITY,
            Vec3::new(48.0, 0.16, 48.0),
            grass,
            [0.0; 3],
            0.10,
            0.65,
            0.0,
        ));
        self.draw_list.push(DrawItem::new(
            MeshKind::Cylinder,
            Vec3::new(0.0, -0.05, 0.0),
            Quat::IDENTITY,
            Vec3::new(17.5, 0.10, 17.5),
            floor_stone,
            [0.0; 3],
            0.14,
            0.70,
            0.0,
        ));
        // Center rotating golden rune ring
        self.draw_list.push(DrawItem::new(
            MeshKind::Torus,
            Vec3::new(0.0, 0.03, 0.0),
            Quat::from_rotation_y(t * 0.28),
            Vec3::new(2.2, 1.0, 2.2),
            rune_col,
            [0.24, 0.17, 0.04],
            0.22,
            0.5,
            0.0,
        ));

        // 12-segment medieval castle ring + front gatehouse
        let wall_r = 18.2;
        for i in 0..12 {
            let angle = (i as f32 / 12.0) * TAU;
            let x = angle.cos() * wall_r;
            let z = angle.sin() * wall_r;
            let rot = Quat::from_rotation_y(-angle + FRAC_PI_2);
            if i == 9 {
                // Front medieval gatehouse arch
                self.draw_list.push(DrawItem::new(
                    MeshKind::Cube,
                    Vec3::new(x, 4.9, z),
                    rot,
                    Vec3::new(8.2, 2.2, 1.4),
                    castle_stone,
                    [0.0; 3],
                    0.28,
                    0.7,
                    0.0,
                ));
                for side in [-2.8_f32, 2.8] {
                    let off = rot * Vec3::new(side, 0.0, 0.0);
                    self.draw_list.push(DrawItem::new(
                        MeshKind::Cube,
                        Vec3::new(x + off.x, 2.9, z + off.z),
                        rot,
                        Vec3::new(1.8, 5.8, 1.6),
                        dark_stone,
                        [0.0; 3],
                        0.30,
                        0.7,
                        0.0,
                    ));
                }
            } else {
                self.draw_list.push(DrawItem::new(
                    MeshKind::Cube,
                    Vec3::new(x, 1.8, z),
                    rot,
                    Vec3::new(9.2, 3.6, 0.9),
                    castle_stone,
                    [0.0; 3],
                    0.28,
                    0.7,
                    0.0,
                ));
                self.draw_list.push(DrawItem::new(
                    MeshKind::Cube,
                    Vec3::new(x, 3.8, z),
                    rot,
                    Vec3::new(9.4, 0.45, 1.1),
                    dark_stone,
                    [0.0; 3],
                    0.30,
                    0.7,
                    0.0,
                ));
            }
        }

        // 4 Watchtowers with anime blue-slate conical roofs & fluttering banners
        for (idx, deg) in [-135.0_f32, -45.0, 45.0, 135.0].iter().enumerate() {
            let rad = deg.to_radians();
            let tx = rad.cos() * (wall_r + 0.6);
            let tz = rad.sin() * (wall_r + 0.6);
            let face_in = Quat::from_rotation_y(-rad - FRAC_PI_2);
            self.draw_list.push(DrawItem::new(
                MeshKind::Cylinder,
                Vec3::new(tx, 3.8, tz),
                Quat::IDENTITY,
                Vec3::new(2.1, 7.6, 2.1),
                castle_stone,
                [0.0; 3],
                0.28,
                0.7,
                0.0,
            ));
            self.draw_list.push(DrawItem::new(
                MeshKind::Cone,
                Vec3::new(tx, 9.7, tz),
                Quat::IDENTITY,
                Vec3::new(2.7, 4.4, 2.7),
                roof_slate,
                [0.0; 3],
                0.32,
                0.6,
                0.0,
            ));
            let flutter = (t * 3.1 + idx as f32 * 1.4).sin() * 0.12;
            let b_off = Vec3::new(-rad.cos() * 2.25, 4.5, -rad.sin() * 2.25);
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                Vec3::new(tx + b_off.x, b_off.y, tz + b_off.z),
                face_in * Quat::from_rotation_x(flutter),
                Vec3::new(0.95, 2.4, 0.06),
                if idx % 2 == 0 { banner_red } else { banner_gold },
                [0.0; 3],
                0.28,
                0.75,
                0.0,
            ));
        }

        // 10 Origami pine trees
        for i in 0..10 {
            let angle = (i as f32 / 10.0) * TAU + 0.22;
            let dist = 23.5 + (i % 2) as f32 * 4.5;
            let x = angle.cos() * dist;
            let z = angle.sin() * dist;
            let s = 0.9 + (i % 3) as f32 * 0.18;
            self.draw_list.push(DrawItem::new(
                MeshKind::Cylinder,
                Vec3::new(x, 1.1 * s, z),
                Quat::IDENTITY,
                Vec3::new(0.32 * s, 2.2 * s, 0.32 * s),
                timber,
                [0.0; 3],
                0.28,
                0.7,
                0.0,
            ));
            self.draw_list.push(DrawItem::new(
                MeshKind::Cone,
                Vec3::new(x, 3.0 * s, z),
                Quat::IDENTITY,
                Vec3::new(1.85 * s, 3.1 * s, 1.85 * s),
                pine,
                [0.0; 3],
                0.30,
                0.65,
                0.0,
            ));
            self.draw_list.push(DrawItem::new(
                MeshKind::Cone,
                Vec3::new(x, 5.1 * s, z),
                Quat::IDENTITY,
                Vec3::new(1.25 * s, 2.7 * s, 1.25 * s),
                pine,
                [0.0; 3],
                0.30,
                0.65,
                0.0,
            ));
        }

        // 5 Drifting paper clouds
        for i in 0..5 {
            let angle = (i as f32 / 5.0) * TAU + t * (0.025 + (i % 3) as f32 * 0.008);
            let r = 28.0 + (i % 2) as f32 * 6.0;
            let cy = 14.5 + (i % 3) as f32 * 2.5 + (t * 0.6 + angle).sin() * 0.35;
            let cpos = Vec3::new(angle.cos() * r, cy, angle.sin() * r);
            self.draw_list.push(DrawItem::new(
                MeshKind::IcoSphere,
                cpos,
                Quat::IDENTITY,
                Vec3::new(3.0, 1.4, 1.9),
                cloud_col,
                [0.0; 3],
                0.20,
                0.4,
                0.0,
            ));
            self.draw_list.push(DrawItem::new(
                MeshKind::IcoSphere,
                cpos + Vec3::new(2.1, -0.25, 0.2),
                Quat::IDENTITY,
                Vec3::new(1.9, 1.05, 1.3),
                cloud_col,
                [0.0; 3],
                0.20,
                0.4,
                0.0,
            ));
        }

        // --- 2. Right-Hand Medieval Magic Wand ---
        if self.show_right_wand {
            let recoil_pos = Vec3::new(0.0, 0.0, self.stats.wand_recoil * 0.045);
            let recoil_rot = Quat::from_rotation_x(self.stats.wand_recoil * 0.16);
            let base_rot = self.last_right_wand.rot * recoil_rot;
            let base_pos = self.last_right_wand.pos + self.last_right_wand.rot * recoil_pos;
            let cyl_align = Quat::from_rotation_x(FRAC_PI_2);
            let wood = [0.46, 0.28, 0.16];
            let brass = [0.86, 0.68, 0.28];
            let paper = [0.97, 0.93, 0.84];

            // Handle
            self.draw_list.push(DrawItem::new(
                MeshKind::Cylinder,
                base_pos + base_rot * Vec3::new(0.0, 0.0, 0.02),
                base_rot * cyl_align,
                Vec3::new(0.014, 0.14, 0.014),
                wood,
                [0.0; 3],
                0.32,
                0.7,
                0.0,
            ));
            // Brass guard
            self.draw_list.push(DrawItem::new(
                MeshKind::Cylinder,
                base_pos + base_rot * Vec3::new(0.0, 0.0, -0.055),
                base_rot * cyl_align,
                Vec3::new(0.018, 0.032, 0.018),
                brass,
                [0.0; 3],
                0.30,
                0.5,
                0.0,
            ));
            // Shaft
            self.draw_list.push(DrawItem::new(
                MeshKind::Cylinder,
                base_pos + base_rot * Vec3::new(0.0, 0.0, -0.18),
                base_rot * cyl_align,
                Vec3::new(0.009, 0.24, 0.009),
                wood,
                [0.0; 3],
                0.32,
                0.7,
                0.0,
            ));
            // Tip socket
            self.draw_list.push(DrawItem::new(
                MeshKind::Cylinder,
                base_pos + base_rot * Vec3::new(0.0, 0.0, -0.30),
                base_rot * cyl_align,
                Vec3::new(0.017, 0.032, 0.017),
                brass,
                [0.0; 3],
                0.30,
                0.5,
                0.0,
            ));
            // Fluttering Japanese paper charm ribbon
            let sway = (t * 5.2).sin() * 0.16;
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                base_pos + base_rot * Vec3::new(0.0, -0.045, -0.24),
                base_rot * Quat::from_euler(glam::EulerRot::XYZ, -0.85 + sway * 0.4, sway, 0.0),
                Vec3::new(0.024, 0.005, 0.11),
                paper,
                [0.0; 3],
                0.28,
                0.85,
                0.0,
            ));
            // Glowing elemental crystal tip
            let elem = self.stats.active_element;
            let boost = 1.0 + self.stats.empower_charge * 1.1;
            let em = elem.emissive();
            let pulse = 0.032 * (1.0 + (t * 4.5).sin() * 0.08 + self.stats.empower_charge * 0.25);
            self.draw_list.push(DrawItem::new(
                MeshKind::IcoSphere,
                base_pos + base_rot * Vec3::new(0.0, 0.0, -0.345),
                base_rot * Quat::from_euler(glam::EulerRot::XYZ, t * 1.4, t * 2.2, 0.0),
                Vec3::splat(pulse),
                elem.color(),
                [em[0] * boost, em[1] * boost, em[2] * boost],
                0.34,
                0.4,
                0.0,
            ));
        }

        // --- 3. Left-Hand Spell Grimoire (3D Diegetic VR HUD) ---
        if self.show_left_grimoire {
            let book_rot = self.last_left_grimoire.rot * Quat::from_rotation_x(0.35);
            let book_pos = self.last_left_grimoire.pos + self.last_left_grimoire.rot * Vec3::new(0.0, 0.04, -0.02);
            let leather = [0.32, 0.16, 0.12];
            let page = [0.96, 0.91, 0.78];

            // Leather cover + angled parchment pages
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                book_pos + book_rot * Vec3::new(0.0, -0.008, 0.0),
                book_rot,
                Vec3::new(0.22, 0.012, 0.16),
                leather,
                [0.0; 3],
                0.32,
                0.7,
                0.0,
            ));
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                book_pos + book_rot * Vec3::new(-0.05, 0.002, 0.0),
                book_rot * Quat::from_rotation_z(-0.12),
                Vec3::new(0.095, 0.012, 0.145),
                page,
                [0.0; 3],
                0.24,
                0.85,
                0.0,
            ));
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                book_pos + book_rot * Vec3::new(0.05, 0.002, 0.0),
                book_rot * Quat::from_rotation_z(0.12),
                Vec3::new(0.095, 0.012, 0.145),
                page,
                [0.0; 3],
                0.24,
                0.85,
                0.0,
            ));

            // 5 floating elemental crystals above the spellbook
            for (i, elem) in MagicElement::ALL.iter().enumerate() {
                let active = *elem == self.stats.active_element;
                let x = (i as f32 - 2.0) * 0.044;
                let z = -0.04 + (i as f32 - 2.0).abs() * 0.008;
                let y = if active {
                    0.070 + (t * 5.0).sin() * 0.006
                } else {
                    0.045
                };
                let sz = if active { 0.022 } else { 0.013 };
                let em = elem.emissive();
                let em_scale = if active { 1.0 } else { 0.4 };
                self.draw_list.push(DrawItem::new(
                    MeshKind::IcoSphere,
                    book_pos + book_rot * Vec3::new(x, y, z),
                    book_rot * Quat::from_rotation_y(t * if active { 2.5 } else { 0.7 }),
                    Vec3::splat(sz),
                    elem.color(),
                    [em[0] * em_scale, em[1] * em_scale, em[2] * em_scale],
                    0.30,
                    0.4,
                    0.0,
                ));
            }

            // Live 3D HP bar
            let hp_frac = (self.stats.hp / self.stats.max_hp).clamp(0.03, 1.0);
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                book_pos + book_rot * Vec3::new(0.0, 0.022, 0.032),
                book_rot,
                Vec3::new(0.16 * hp_frac, 0.012, 0.016),
                [0.92, 0.25, 0.34],
                [0.25, 0.04, 0.08],
                0.20,
                0.4,
                0.0,
            ));
            // Live 3D MP bar
            let mp_frac = (self.stats.mp / self.stats.max_mp).clamp(0.03, 1.0);
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                book_pos + book_rot * Vec3::new(0.0, 0.022, 0.056),
                book_rot,
                Vec3::new(0.16 * mp_frac, 0.012, 0.016),
                [0.22, 0.56, 0.96],
                [0.05, 0.18, 0.45],
                0.20,
                0.4,
                0.0,
            ));
        }

        // --- 4. Medieval Paper-Cutout Enemies ---
        let player_xz = Vec3::new(self.player_offset.x, 0.0, self.player_offset.z);
        for e in &self.enemies {
            let to_p = Vec3::new(player_xz.x - e.pos.x, 0.0, player_xz.z - e.pos.z)
                .normalize_or(Vec3::Z);
            let yaw = to_p.x.atan2(to_p.z);
            let wobble = (t * 4.2 + e.bob_phase).cos() * 0.08;
            let erot = Quat::from_rotation_y(yaw + std::f32::consts::PI) * Quat::from_rotation_z(wobble);
            let flash = if e.hit_flash > 0.0 { 1.0 } else { 0.0 };

            // Cutout flat body
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                e.pos,
                erot,
                Vec3::new(0.85, 1.15, 0.26),
                e.kind.body_color(),
                [0.0; 3],
                0.34,
                0.75,
                flash,
            ));
            // Helmet / head
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                e.pos + erot * Vec3::new(0.0, 0.80, 0.02),
                erot,
                Vec3::new(0.56, 0.50, 0.22),
                e.kind.accent_color(),
                [0.0; 3],
                0.30,
                0.7,
                flash,
            ));
            // Glowing anime eyes
            for ex in [-0.12_f32, 0.12] {
                self.draw_list.push(DrawItem::new(
                    MeshKind::Cube,
                    e.pos + erot * Vec3::new(ex, 0.82, -0.12),
                    erot,
                    Vec3::new(0.10, 0.12, 0.05),
                    [0.98, 0.95, 0.72],
                    [0.65, 0.50, 0.10],
                    0.35,
                    0.2,
                    0.0,
                ));
            }
            // Cutout shield
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                e.pos + erot * Vec3::new(0.56, 0.05, -0.08),
                erot * Quat::from_rotation_z(-0.15),
                Vec3::new(0.32, 0.55, 0.12),
                e.kind.accent_color(),
                [0.0; 3],
                0.30,
                0.7,
                flash,
            ));
            // Elemental weakness crystal crest
            self.draw_list.push(DrawItem::new(
                MeshKind::IcoSphere,
                e.pos + erot * Vec3::new(0.0, 1.16, 0.0),
                erot,
                Vec3::splat(0.11),
                e.weak_to.color(),
                e.weak_to.emissive(),
                0.28,
                0.3,
                0.0,
            ));
            // Floating HP bar bg & fill
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                e.pos + erot * Vec3::new(0.0, 1.44, 0.0),
                erot,
                Vec3::new(0.84, 0.10, 0.03),
                [0.16, 0.12, 0.18],
                [0.0; 3],
                0.15,
                0.2,
                0.0,
            ));
            let hp_frac = (e.hp / e.max_hp).clamp(0.02, 1.0);
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                e.pos + erot * Vec3::new(0.0, 1.44, -0.015),
                erot,
                Vec3::new(0.80 * hp_frac, 0.075, 0.04),
                [0.94, 0.30, 0.32],
                [0.25, 0.04, 0.04],
                0.12,
                0.2,
                0.0,
            ));
        }

        // --- 5. Active Magic Projectiles ---
        for p in &self.projectiles {
            let col = p.element.color();
            let em = p.element.emissive();
            match p.element {
                MagicElement::Wind => {
                    self.draw_list.push(DrawItem::new(
                        MeshKind::Cube,
                        p.pos,
                        p.rot,
                        Vec3::new(0.30, 0.035, 0.15),
                        col,
                        em,
                        0.30,
                        0.5,
                        0.0,
                    ));
                }
                MagicElement::Fire => {
                    self.draw_list.push(DrawItem::new(
                        MeshKind::IcoSphere,
                        p.pos,
                        p.rot,
                        Vec3::splat(0.18 * p.scale),
                        col,
                        em,
                        0.32,
                        0.4,
                        0.0,
                    ));
                }
                MagicElement::Water => {
                    self.draw_list.push(DrawItem::new(
                        MeshKind::Cone,
                        p.pos,
                        p.rot,
                        Vec3::new(0.12, 0.45, 0.12),
                        col,
                        em,
                        0.30,
                        0.3,
                        0.0,
                    ));
                }
                MagicElement::Dark => {
                    self.draw_list.push(DrawItem::new(
                        MeshKind::IcoSphere,
                        p.pos,
                        p.rot,
                        Vec3::splat(0.16),
                        col,
                        em,
                        0.34,
                        0.3,
                        0.0,
                    ));
                    self.draw_list.push(DrawItem::new(
                        MeshKind::Torus,
                        p.pos,
                        p.rot * Quat::from_rotation_x(0.8),
                        Vec3::splat(0.22),
                        [0.15, 0.05, 0.26],
                        [0.55, 0.12, 0.90],
                        0.34,
                        0.3,
                        0.0,
                    ));
                }
                MagicElement::Health => {}
            }
        }

        // --- 6. Paper Burst Particles & Healing Petals ---
        for p in &self.particles {
            let s = (p.lifetime / p.max_lifetime).clamp(0.05, 1.0);
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                p.pos,
                p.rot,
                Vec3::new(0.11 * s, 0.018 * s, 0.11 * s),
                p.color,
                p.emissive,
                0.24,
                0.7,
                0.0,
            ));
        }

        for h in &self.petals {
            let s = (h.lifetime / 1.25).clamp(0.1, 1.0);
            let pos = Vec3::new(
                h.center.x + h.angle.cos() * h.radius,
                h.y,
                h.center.z + h.angle.sin() * h.radius,
            );
            let (col, em) = if h.is_gold {
                ([1.0, 0.88, 0.45], [0.60, 0.45, 0.10])
            } else {
                (MagicElement::Health.color(), MagicElement::Health.emissive())
            };
            self.draw_list.push(DrawItem::new(
                MeshKind::Cube,
                pos,
                Quat::from_euler(glam::EulerRot::XYZ, t * 2.2, t * 4.0 + h.angle, 0.0),
                Vec3::new(0.10 * s, 0.016 * s, 0.14 * s),
                col,
                em,
                0.20,
                0.7,
                0.0,
            ));
        }
    }
}
