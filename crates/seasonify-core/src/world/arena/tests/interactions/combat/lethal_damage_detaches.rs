use super::*;

#[test]
fn lethal_damage_detaches_parts_with_the_authored_impulse_before_despawn() -> Result<(), String> {
    let mut pack = one_way_pack()?;
    pack["entities"][1]["health"]["onDeath"] = json!([
        {"kind":"detachParts","partIds":["wing"],"impulseDipS":120},
        {"kind":"emitParticles","particle":"duel.explosion","count":2,"speedDipS":5}
    ]);
    let mut duel = with_attached_wing(pack)?;
    let host = duel.actor("duel.right")?.0;
    duel.queue(WorldCommand::Damage {
        source: None,
        target: host,
        amount: 8.0,
    });
    duel.queue(WorldCommand::Despawn {
        source: None,
        target: host,
    });
    let frames = duel.step();
    assert!(duel.sim.world_arena().entities().get(host).is_none());
    assert_eq!(particle_count(&frames[0], "duel.explosion"), 2);
    let part = duel.actor("duel.wing")?.1;
    assert_eq!(part.assembly.parent, None);
    assert_eq!(part.anchor, Anchor::Free);
    assert_eq!(part.kin.vel[1], -60.0);
    Ok(())
}
