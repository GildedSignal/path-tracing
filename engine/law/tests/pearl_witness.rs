//! The pearl witness: the throwable row's gravity-then-drag, the ray's one clip mode, and the
//! landing's hand-over to the owner.
//!
//! These rows were `pearl.rs`'s own until the fold and are moved here whole, beside
//! `fireball_witness.rs`: every bit pattern is the jar's (`evidence.txt` and `check-adv-out.txt`
//! name the lines), and `pearl_momentum.tsv` carries both DataVersions' owner velocity.

use law::basis::body::{margin, trace, Hit, Target};
use law::basis::cell::DATA_VERSION;
use law::neighbor::Direction;
use law::pearl::{pearl_tick, PearlState, PEARL_HEIGHT, PEARL_WIDTH};
use law::{Aabb, Block, BoxWorld, Fluid, FluidFlowBlock, FluidKind, Vec3};

#[test]
fn pearl_air_and_water_drag_gravity_order_witnesses() {
    let world = BoxWorld::default();
    let v0 = Vec3::new(0.4, 0.5, -0.2);
    let p0 = Vec3::new(0.5, 70.0, 0.5);

    // Air 8 ticks (evidence.txt:138-153) + 20 ticks continuity (check-adv-out.txt:3)
    let mut air = PearlState::new(p0, v0);
    let air_expected = [
        (
            [0x3fd9_5810_6666_6667, 0x3fdd_c779_ab85_1eb8, 0xbfc9_5810_6666_6667],
            [0x3fec_ac08_3333_3334, 0x4051_9dc7_79ab_851f, 0x3fd3_53f7_cccc_cccc],
        ),
        (
            [0x3fd9_172e_f8ca_819a, 0x3fdb_94a2_c30c_aa32, 0xbfc9_172e_f8ca_819a],
            [0x3ff4_9bcf_d7cc_3a00, 0x4051_b95c_1c6e_91c9, 0x3fbb_2181_419e_2ffc],
        ),
        (
            [0x3fd8_d6f3_a347_1210, 0x3fd9_676c_b8b6_3d6a, 0xbfc8_d6f3_a347_1210],
            [0x3ffa_d18c_c09d_fe84, 0x4051_d2c3_8927_4806, 0xbfb6_8c66_04ef_f424],
        ),
        (
            [0x3fd8_975c_bca8_c08b, 0x3fd7_3fc9_23e3_af79, 0xbfc8_975c_bca8_c08b],
            [0x4000_7bb1_f7e4_1753, 0x4051_ea03_524b_2bb5, 0xbfd1_eec7_df90_5d4e],
        ),
        (
            [0x3fd8_5868_9ffc_b8fa, 0x3fd5_1da9_c0d9_b1be, 0xbfc8_5868_9ffc_b8fa],
            [0x4003_86bf_0be3_ae72, 0x4051_ff20_fc0c_0567, 0xbfde_1afc_2f8e_b9cb],
        ),
        (
            [0x3fd8_1a15_ac85_c7de, 0x3fd3_0100_7061_622a, 0xbfc8_1a15_ac85_c7de],
            [0x4006_8a01_c174_676e, 0x4052_1221_fc7c_66c9, 0xbfe5_1403_82e8_cedd],
        ),
        (
            [0x3fd7_dc62_45b1_9394, 0x3fd0_e9bf_376a_cf55, 0xbfc7_dc62_45b1_9394],
            [0x4009_858e_0a2a_99e0, 0x4052_230b_bbb3_d198, 0xbfeb_0b1c_1455_33c2],
        ),
        (
            [0x3fd7_9f4c_d30d_f130, 0x3fcd_afb0_7d60_d7b5, 0xbfc7_9f4c_d30d_f130],
            [0x400c_7977_a48c_5806, 0x4052_31e3_93f2_8204, 0xbff0_7977_a48c_5807],
        ),
    ];
    for (i, (v_exp, p_exp)) in air_expected.iter().enumerate() {
        assert!(pearl_tick(&world, &mut air, &[], true).is_none());
        assert_eq!([air.vel.x.to_bits(), air.vel.y.to_bits(), air.vel.z.to_bits()], *v_exp, "air t{} v", i + 1);
        assert_eq!([air.pos.x.to_bits(), air.pos.y.to_bits(), air.pos.z.to_bits()], *p_exp, "air t{} pos", i + 1);
    }
    for _ in 9..=20 {
        assert!(pearl_tick(&world, &mut air, &[], true).is_none());
    }
    assert_eq!(air.tick_count, 20);

    // Enters water at t4 (evidence.txt:155-170)
    let mut wet = PearlState::new(p0, v0);
    let wet_expected = [
        (
            [0x3fd3_df29_5463_d8c7, 0x3fd2_c986_197d_8450, 0xbfc3_df29_5463_d8c7],
            [0x3fff_c957_15b6_f4b6, 0x4051_e58d_0f40_c58a, 0xbfcf_255c_56db_d2d9],
        ),
        (
            [0x3fcf_cb75_5bc5_d1c7, 0x3fca_fcce_64c7_8438, 0xbfbf_cb75_5bc5_d1c7],
            [0x4001_e162_e097_d777, 0x4051_f30b_7673_294c, 0xbfd7_858b_825f_5dde],
        ),
        (
            [0x3fc9_6f91_1c93_bf4b, 0x3fc2_849c_f0e6_a789, 0xbfb9_6f91_1c93_bf4b],
            [0x4003_785b_f261_136c, 0x4051_fc4d_c4eb_9ca0, 0xbfdd_e16f_c984_4db1],
        ),
        (
            [0x3fc4_5940_e8bf_b60f, 0x3fb7_7c1d_f1cf_0d65, 0xbfb4_5940_e8bf_b60f],
            [0x4004_bdf0_00ed_0ecd, 0x4052_022c_cc68_1063, 0xbfe1_7be0_01da_1d9a],
        ),
        (
            [0x3fc0_4767_24ab_383b, 0x3fa9_49a8_c49b_a688, 0xbfb0_4767_24ab_383b],
            [0x4005_c266_7337_c251, 0x4052_0556_0180_a3d8, 0xbfe3_84cc_e66f_84a1],
        ),
    ];
    for t in 1..=8 {
        if t == 4 {
            wet.in_water = true;
        }
        assert!(pearl_tick(&world, &mut wet, &[], true).is_none());
        if t >= 4 {
            let (v_exp, p_exp) = wet_expected[t - 4];
            assert_eq!([wet.vel.x.to_bits(), wet.vel.y.to_bits(), wet.vel.z.to_bits()], v_exp, "wet t{t} v");
            assert_eq!([wet.pos.x.to_bits(), wet.pos.y.to_bits(), wet.pos.z.to_bits()], p_exp, "wet t{t} pos");
        }
    }
}

#[test]
fn pearl_margin_clip_modes_and_landing_witnesses() {
    // computeMargin(tickCount) (evidence.txt:191-200, check-adv-out.txt:7)
    let expected_margins = [0.0f32, 0.0, 0.0, 0.05, 0.1, 0.15, 0.2, 0.25, 0.3, 0.3, 0.3, 0.3, 0.3];
    for (t, &exp) in expected_margins.iter().enumerate() {
        assert_eq!(margin(t as i32).to_bits(), exp.to_bits(), "t={t}");
    }
    assert_eq!(margin(1000).to_bits(), 0.3f32.to_bits());

    // Clip-mode corridor (evidence.txt:186-189): grass(empty collider) x=2, water x=3, stone x=4
    let mut corridor = BoxWorld::default();
    corridor.fill([-4, 63, -4], [8, 63, 4], Block::full());
    corridor.set([2, 65, 0], Block { air: false, ..Block::default() });
    corridor.set(
        [3, 65, 0],
        Block {
            air: false,
            fluid: Fluid {
                kind: FluidKind::Water,
                raw_amount: Some(8),
                raw_falling: Some(false),
                ..Fluid::default()
            },
            fluid_flow: Some(FluidFlowBlock::default()),
            ..Block::default()
        },
    );
    corridor.fill([4, 64, 0], [4, 66, 0], Block::full());
    let probe = PearlState::new(Vec3::new(0.5, 65.5, 0.5), Vec3::new(5.0, 0.0, 0.0));
    assert_eq!(
        trace(&corridor, probe.pos, probe.vel, probe.tick_count, (PEARL_WIDTH, PEARL_HEIGHT), &[]).0,
        Hit::Block {
            location: Vec3::new(
                f64::from_bits(0x4010_0000_0000_0000),
                f64::from_bits(0x4050_6000_0000_0000),
                f64::from_bits(0x3fe0_0000_0000_0000),
            ),
            face: Direction::West,
        }
    );

    // Entity hit wins over block hit + margin sweep
    let entity = Target {
        id: 7,
        aabb: Aabb::new(1.5, 65.0, 0.0, 2.5, 66.0, 1.0),
        can_hit: true,
    };
    assert_eq!(
        trace(&corridor, probe.pos, probe.vel, probe.tick_count, (PEARL_WIDTH, PEARL_HEIGHT), &[entity]).0,
        Hit::Entity { id: 7, location: Vec3::new(1.5, 65.5, 0.5) }
    );

    // trace2-landing (evidence.txt:175-185): stone top face y=64, start (0.5, 65.5, 0.5), vy=-1.0
    let mut floor = BoxWorld::default();
    floor.fill([-4, 63, -4], [4, 63, 4], Block::full());
    let mut p2 = PearlState::new(Vec3::new(0.5, 65.5, 0.5), Vec3::new(0.0, -1.0, 0.0));
    assert!(pearl_tick(&floor, &mut p2, &[], true).is_none());
    assert_eq!(p2.pos.y.to_bits(), 0x4050_1ebd_3c2b_851f); // evidence.txt:177
    assert_eq!(p2.fall_distance.to_bits(), 0x0000_0000_0000_0000); // evidence.txt:178
    let landing = pearl_tick(&floor, &mut p2, &[], true).expect("lands on t2");
    assert_eq!(p2.pos.y.to_bits(), 0x4050_0000_0000_0000); // face y=64.0 (evidence.txt:180)
    assert_eq!(landing.teleport_pos.y.to_bits(), 0x4050_1ebd_3c2b_851f); // old_pos (evidence.txt:184)
    assert_ne!(landing.teleport_pos, p2.pos);
    assert!(landing.reset_fall_distance);
    assert_eq!(landing.damage, 5.0);
    assert_eq!(p2.fall_distance.to_bits(), 0);
    // The table as it stands: deleting a row fails the build.
    assert_eq!(include_str!("data/pearl_momentum.tsv").lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty()).count(),
        2, "pearl_momentum.tsv rows");
    let version = DATA_VERSION.to_string();
    let expected = include_str!("data/pearl_momentum.tsv").lines()
        .find_map(|line| line.split_once('\t').filter(|(id, _)| *id == version).map(|(_, bits)| bits))
        .expect("jar momentum witness for the selected DataVersion");
    let velocity = landing.owner_velocity(Vec3::new(0.25, -0.125, 0.5));
    assert_eq!([velocity.x.to_bits(), velocity.y.to_bits(), velocity.z.to_bits()].as_slice(),
        expected.split('\t').map(|field| u64::from_str_radix(field, 16).unwrap()).collect::<Vec<_>>());

    // fastDrop v=-3 (check-adv-out.txt:8-9)
    let mut fast = PearlState::new(Vec3::new(0.5, 70.5, 0.5), Vec3::new(0.0, -3.0, 0.0));
    assert!(pearl_tick(&floor, &mut fast, &[], true).is_none());
    assert!(pearl_tick(&floor, &mut fast, &[], true).is_none());
    let fast_land = pearl_tick(&floor, &mut fast, &[], true).expect("lands on t3");
    assert_eq!(fast.pos.y, 64.0);
    assert_eq!(fast_land.teleport_pos, fast.old_pos);
    assert_eq!((fast_land.teleport_pos.y - fast.pos.y).to_bits(), 0x3fe0_0758_f6d2_ed80); // 0x1.00758f6d2ed8p-1, check-adv-out.txt:9

    // wallHit v=+5 (check-adv-out.txt:10-11)
    let mut wall = PearlState::new(Vec3::new(0.5, 65.5, 0.5), Vec3::new(5.0, 0.0, 0.0));
    let wall_land = pearl_tick(&corridor, &mut wall, &[], true).expect("hits wall on t1");
    assert_eq!(wall.pos.x, 4.0);
    assert_eq!(wall.pos.y.to_bits(), 0x4050_5ea7_ef9d_b22d); // 0x1.05ea7ef9db22dp6
    assert_eq!(wall_land.teleport_pos, Vec3::new(0.5, 65.5, 0.5));
    assert_eq!((wall_land.teleport_pos.y - wall.pos.y).to_bits(), 0x3f95_8106_24dd_3000); // 0x1.5810624dd3p-6
}
