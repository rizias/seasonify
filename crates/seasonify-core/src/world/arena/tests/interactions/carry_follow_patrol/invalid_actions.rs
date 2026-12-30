use super::*;

#[test]
fn invalid_actions_are_rejected_at_the_pack_boundary() -> Result<(), String> {
    let reg = ContentRegistry::with_built_ins();
    let index = reg.known_content_index();
    let mut source = pack(&[carrier("test.owner", 0.5)])?;
    for (field, action) in [
        ("targetTags", json!({"kind":"carry","targetTags":[]})),
        ("targetTags", json!({"kind":"carry","targetTags":[" "]})),
        (
            "stopDistDip",
            json!({"kind":"carry","targetTags":["a"],"stopDistDip":-1}),
        ),
        (
            "clip",
            json!({"kind":"carry","targetTags":["a"],"clip":"test.missing"}),
        ),
        (
            "targetTag",
            json!({"kind":"dropCarried","where":{"kind":"socket","targetTag":"","socketKind":"seat"}}),
        ),
        (
            "targetTags",
            json!({"kind":"followTarget","targetTags":[],"keepDistDip":0}),
        ),
        (
            "keepDistDip",
            json!({"kind":"followTarget","targetTags":["a"],"keepDistDip":-1}),
        ),
        (
            "pauseSec",
            json!({"kind":"patrol","waypoints":"surface","pauseSec":-1}),
        ),
        (
            "waypoints",
            json!({"kind":"patrol","waypoints":{"kind":"band","minFraction":-0.1}}),
        ),
        (
            "waypoints",
            json!({"kind":"patrol","waypoints":{"kind":"band","maxFraction":1.1}}),
        ),
        (
            "waypoints",
            json!({"kind":"patrol","waypoints":{"kind":"band","minFraction":0.6,"maxFraction":0.4}}),
        ),
    ] {
        source["entities"][0]["behaviors"][0]["action"] = action;
        let err = parse_and_validate_pack_v3(&source.to_string(), &index)
            .err()
            .ok_or_else(|| format!("accepted invalid {field}"))?;
        assert!(err.contains(field), "{field}: {err}");
    }
    Ok(())
}
