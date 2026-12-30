use super::*;

pub const MAX_RIG_BONES: usize = 32;

pub const MAX_ENTITY_BEHAVIORS: usize = 64;

pub const MAX_ENTITY_SOCKETS: usize = 32;

pub const MAX_TAG_BITS: usize = 256;

pub const MAX_BLUEPRINT_PARTS: usize = crate::world::MAX_BLUEPRINT_PARTS_V3;

pub(super) const MASK_WORDS: usize = MAX_TAG_BITS / 64;

const DEFAULT_THINK_INTERVAL_TICKS: u32 = 6;

pub(super) const GOLDEN_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

pub(super) const MIX_C1: u64 = 0xBF58_476D_1CE4_E5B9;

pub(super) const MIX_C2: u64 = 0x94D0_49BB_1331_11EB;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceRef {
    TaskbarTop(MonitorInstanceId),
    ScreenBottom(MonitorInstanceId),
    ScreenTop(MonitorInstanceId),
    WindowTop(WindowInstanceId),
    WindowBottom(WindowInstanceId),
}

impl SurfaceRef {
    pub const fn monitor(&self) -> Option<MonitorInstanceId> {
        match *self {
            Self::TaskbarTop(m) | Self::ScreenBottom(m) | Self::ScreenTop(m) => Some(m),
            Self::WindowTop(_) | Self::WindowBottom(_) => None,
        }
    }

    pub const fn monitor_or(&self, fallback: MonitorInstanceId) -> MonitorInstanceId {
        match self.monitor() {
            Some(m) => m,
            None => fallback,
        }
    }

    pub const fn window(&self) -> Option<WindowInstanceId> {
        match *self {
            Self::WindowTop(w) | Self::WindowBottom(w) => Some(w),
            Self::TaskbarTop(_) | Self::ScreenBottom(_) | Self::ScreenTop(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Anchor {
    Surface {
        surface: SurfaceRef,
        offset_x: f32,
    },
    Socket {
        host: EntityInstanceId,
        socket: u8,
    },
    #[default]
    Free,
}

impl Anchor {
    pub fn remap_handles<F>(&mut self, mut remap: F)
    where
        F: FnMut(EntityInstanceId) -> Option<EntityInstanceId>,
    {
        if let Self::Socket { host, socket } = *self {
            *self = match remap(host) {
                Some(new_host) => Self::Socket {
                    host: new_host,
                    socket,
                },
                None => Self::Free,
            };
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kinematics {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
    pub rotation_rad: f32,
    pub spin_rad_s: f32,
    pub facing_right: bool,
    pub grounded: bool,
}

impl Default for Kinematics {
    fn default() -> Self {
        Self {
            pos: [0.0, 0.0],
            vel: [0.0, 0.0],
            rotation_rad: 0.0,
            spin_rad_s: 0.0,
            facing_right: true,
            grounded: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutPiece {
    pub scale: [f32; 2],
    pub particle: Option<crate::world::ParticleId>,
    pub count: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ProjectileOwner {
    pub source: Option<EntityInstanceId>,
    pub teams: TagMask,
}

impl ProjectileOwner {
    pub(crate) fn may_hit(self, id: EntityInstanceId, tags: TagMask) -> bool {
        self.source != Some(id) && !self.teams.intersects(&tags)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LocomotionState {
    Building(ConstructionClock),
    Retained {
        offset_dip: [f32; 2],
        resting: bool,
    },
    #[default]
    Static,
    Walking {
        target_x: f32,
        running: bool,
    },
    Hopping {
        airborne: bool,
        phase_t: f32,
        start: [f32; 2],
        target: [f32; 2],
        apex_px: f32,
    },
    Crawling {
        burrowed: bool,
        emerge_frac: f32,
        phase_t: f32,
    },
    Perching(super::super::perch::PerchMotion),
    PerchingFlight {
        t: f32,
        duration_sec: f32,
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        p3: [f32; 2],
    },
    FreeFlying {
        heading_rad: f32,
        wander_t: f32,
    },
    Wheeled {
        speed_dip_s: f32,
        wheel_angle_rad: f32,
    },
    Ballistic {
        resting: bool,
        cut: Option<CutPiece>,
    },
    Projectile {
        traveled_dip: f32,
        target: Option<EntityInstanceId>,
        owner: ProjectileOwner,
    },
}

impl LocomotionState {
    pub const FALLING: Self = Self::Ballistic {
        resting: false,
        cut: None,
    };
    pub const RESTING: Self = Self::Ballistic {
        resting: true,
        cut: None,
    };

    pub(crate) const fn cut_piece(&self) -> Option<CutPiece> {
        match *self {
            Self::Ballistic { cut, .. } => cut,
            _ => None,
        }
    }

    pub const fn emerge_fraction(self) -> Option<f32> {
        match self {
            Self::Crawling { emerge_frac, .. } => Some(emerge_frac),
            _ => None,
        }
    }

    pub fn remap_handles<F>(&mut self, mut remap: F)
    where
        F: FnMut(EntityInstanceId) -> Option<EntityInstanceId>,
    {
        match self {
            Self::Projectile { target, owner, .. } => {
                *target = target.and_then(&mut remap);
                owner.source = owner.source.and_then(&mut remap);
            }
            Self::Perching(m) => {
                m.delivery = m.delivery.and_then(|mut job| {
                    job.assembly = remap(job.assembly)?;
                    Some(job)
                });
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum EventPhase {
    #[default]
    Approach,
    Perform,
    Firing {
        fired: u8,
    },
    Tracking,
    Transferring,
    Patrolling {
        right: bool,
        resume_at: f32,
    },
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum MotionIntent {
    #[default]
    None,
    WalkForward,
    MoveToPoint {
        target: [f32; 2],
        run: bool,
        stop_dist_dip: f32,
    },
    HoldInPlace,
    FleeFrom {
        threat_pos: [f32; 2],
        run: bool,
    },
    FollowEntity {
        target: EntityInstanceId,
        keep_dist_dip: f32,
    },
}

impl MotionIntent {
    pub fn remap_handles<F>(&mut self, mut remap: F)
    where
        F: FnMut(EntityInstanceId) -> Option<EntityInstanceId>,
    {
        if let Self::FollowEntity {
            target,
            keep_dist_dip,
        } = *self
        {
            *self = match remap(target) {
                Some(new_target) => Self::FollowEntity {
                    target: new_target,
                    keep_dist_dip,
                },
                None => Self::None,
            };
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveEvent {
    pub rule: u8,
    pub phase: EventPhase,
    pub elapsed: f32,
    pub target: Option<EntityInstanceId>,
    pub socket: Option<u8>,
    pub intent: MotionIntent,
}

impl ActiveEvent {
    pub fn remap_handles<F>(&mut self, mut remap: F)
    where
        F: FnMut(EntityInstanceId) -> Option<EntityInstanceId>,
    {
        self.target = self.target.and_then(&mut remap);
        self.intent.remap_handles(remap);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrainState {
    pub cooldowns: [f32; MAX_ENTITY_BEHAVIORS],
    pub active: Option<ActiveEvent>,
    pub idle_sec: f32,
    pub think_phase: u8,
    pub last_command_failed: bool,
    pub failed_rule: Option<u8>,
    pub host_events: crate::world::HostWindowEventFlags,
}

impl BrainState {
    pub const fn for_phase(phase: u32) -> Self {
        Self {
            cooldowns: [0.0; MAX_ENTITY_BEHAVIORS],
            active: None,
            idle_sec: 0.0,
            think_phase: (phase % DEFAULT_THINK_INTERVAL_TICKS) as u8,
            last_command_failed: false,
            failed_rule: None,
            host_events: crate::world::HostWindowEventFlags {
                minimized: false,
                dragged: false,
                shaken: false,
                closed: false,
            },
        }
    }
}

impl Default for BrainState {
    fn default() -> Self {
        Self::for_phase(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompactBonePose {
    pub offset_dip: [f32; 2],
    pub rotation_deg: f32,
    pub scale_milli: [i16; 2],
}
