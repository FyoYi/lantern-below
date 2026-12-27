use crate::sim_math::Vec2;
use crate::weapon::WeaponKind;

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub enum SoundCue {
    Footstep {
        running: bool,
    },
    Jump,
    Land,
    Equip(WeaponKind),
    DaggerSwing,
    SpearThrust,
    SpearBrace,
    SpearChargeStart,
    SpearChargeFull,
    SpearThrow {
        power: f32,
    },
    SpearWallHit {
        pos: Vec2,
    },
    SpearDrop {
        pos: Vec2,
    },
    SpearPickup,
    ModeSelector,
    CarbineDryFire,
    CarbineAim,
    ShotgunBlast,
    SuppressedShotgunBlast,
    ShotgunPump,
    ShotgunShellLoad,
    SniperRoundLoad,
    ShotgunDryFire,
    CrossbowFire,
    CrossbowDraw,
    CrossbowLatch,
    BulletWallHit {
        pos: Vec2,
    },
    HitTrainingTarget {
        pos: Vec2,
        moving: bool,
        heavy: bool,
    },
    HitEnemy {
        pos: Vec2,
        heavy: bool,
    },
    EnemyDeath {
        pos: Vec2,
    },
    HitConfirm,
    KillConfirm,
    EnemySpawn,
    SentinelWindup {
        pos: Vec2,
    },
    SentinelFire {
        pos: Vec2,
    },
    BoltImpact {
        pos: Vec2,
    },
    PlayerHurt,
    WaveIncoming,
    WaveClear,
    Victory,
    Defeat,
    GrenadePinPull,
    GrenadeThrow,
    GrenadeBounce {
        pos: Vec2,
    },
    FragExplode {
        pos: Vec2,
    },
    SmokeDeploy {
        pos: Vec2,
    },
    FireIgnite {
        pos: Vec2,
    },
}
