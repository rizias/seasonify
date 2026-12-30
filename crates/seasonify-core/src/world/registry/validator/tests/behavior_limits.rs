use super::*;

#[test]
fn rejects_behavior_rule_priority_above_199_cooldown_below_0_1_and_duration_above_600() {
    for (rule_fields, expected_path) in [
        (
            r#""priority": 200, "cooldownSec": 1.0, "maxDurationSec": 10.0"#,
            "entities[0].behaviors[0].priority",
        ),
        (
            r#""priority": 50, "cooldownSec": 0.05, "maxDurationSec": 10.0"#,
            "entities[0].behaviors[0].cooldownSec",
        ),
        (
            r#""priority": 50, "cooldownSec": 1.0, "maxDurationSec": 600.5"#,
            "entities[0].behaviors[0].maxDurationSec",
        ),
    ] {
        let raw = wrap_pack_with_body(
            "",
            &format!(
                r#"[{{
                  "id": "author.rule-bounds",
                  "category": "pet",
                  "names": {{"en": "Dog", "ru": "Пёс"}},
                  "locomotion": {{ "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 }},
                  "behaviors": [{{
                    "id": "r", {rule_fields},
                    "when": {{ "kind": "always" }},
                    "action": {{ "kind": "roamSurface" }}
                  }}],
                  "visual": {{ "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }}
                }}]"#
            ),
        );
        assert_err_contains(&raw, expected_path);
    }
}

#[test]
fn rejects_broken_references_for_rig_clip_particle_medium_blueprint_gate_and_entity() {
    let cases = [
        (
            "",
            r#"[{"id":"author.bad-rig","category":"pet","names":{"en":"A","ru":"А"},"locomotion":{"kind":"walker","walkSpeedDipS":40.0,"runSpeedDipS":80.0},"visual":{"kind":"proceduralRig","rigId":"missing.rig"}}]"#,
            "entities[0].visual.rigId",
        ),
        (
            "",
            r#"[{"id":"author.bad-clip","category":"pet","names":{"en":"A","ru":"А"},"locomotion":{"kind":"walker","walkSpeedDipS":40.0,"runSpeedDipS":80.0},"behaviors":[{"id":"r","priority":10,"cooldownSec":1.0,"maxDurationSec":5.0,"when":{"kind":"always"},"action":{"kind":"playClipInPlace","clip":"missing.clip"}}],"visual":{"kind":"proceduralRig","rigId":"builtin.corgi-dog"}}]"#,
            "entities[0].behaviors[0].action.clip",
        ),
        (
            "",
            r#"[{"id":"author.bad-particle","category":"pet","names":{"en":"A","ru":"А"},"locomotion":{"kind":"walker","walkSpeedDipS":40.0,"runSpeedDipS":80.0},"emitters":[{"particle":"missing.particle","ratePerSec":1.0}],"visual":{"kind":"proceduralRig","rigId":"builtin.corgi-dog"}}]"#,
            "entities[0].emitters[0].particle",
        ),
        (
            "",
            r#"[{"id":"author.bad-med","category":"pet","names":{"en":"A","ru":"А"},"spawn":{"enter":{"kind":"fromCover","medium":"missing.medium","minDepthDip":2.0}},"locomotion":{"kind":"walker","walkSpeedDipS":40.0,"runSpeedDipS":80.0},"visual":{"kind":"proceduralRig","rigId":"builtin.corgi-dog"}}]"#,
            "entities[0].spawn.enter.medium",
        ),
        (
            "",
            r#"[{"id":"author.bad-bp","category":"structure","names":{"en":"A","ru":"А"},"blueprint":"missing.blueprint","locomotion":{"kind":"staticAnchored"},"visual":{"kind":"proceduralRig","rigId":"builtin.spruce-tree"}}]"#,
            "entities[0].blueprint",
        ),
        (
            "",
            r#"[{"id":"author.bad-gate","gate":"missing.toggle","category":"pet","names":{"en":"A","ru":"А"},"locomotion":{"kind":"walker","walkSpeedDipS":40.0,"runSpeedDipS":80.0},"visual":{"kind":"proceduralRig","rigId":"builtin.corgi-dog"}}]"#,
            "entities[0].gate",
        ),
        (
            r##""decor":[{"id":"author.bad-decor","kind":"strand","attachTo":["windowTop"],"strand":{"segmentDip":10.0,"rope":{"widthDip":3.0,"colors":["#FFFFFF"]}},"cut":{"byCursor":true,"minCursorSpeedDipS":400.0,"piece":"missing.piece"}}],"##,
            "[]",
            "decor[0].cut.piece",
        ),
    ];
    for (extra, body, expected) in cases {
        assert_err_contains(&wrap_pack_with_body(extra, body), expected);
    }
}

fn sprite_entity(id: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "category": "pet", "names": {"en": "A", "ru": "А"},
        "visual": {"kind": "spriteSheet", "sheetPath": "test.png", "frameWPx": 1, "frameHPx": 1}
    })
}

#[test]
fn rejects_spawn_child_cycle_through_alias() {
    let mut entity = sprite_entity("author.a");
    entity["aliases"] = serde_json::json!(["author.old"]);
    entity["lifecycle"] = serde_json::json!({"stages": [{
        "id": "born", "onEnter": [{"kind": "spawnChild", "entity": "author.old"}]
    }]});
    let raw = wrap_pack_with_body("", &format!("[{entity}]"));
    assert_err_contains(
        &raw,
        "unguarded spawnChild cycle detected (author.a -> author.a)",
    );
}

#[test]
fn rejects_drop_physical_prop_cycle_through_normalized_alias() {
    let mut entity = sprite_entity("author.a");
    entity["aliases"] = serde_json::json!(["author.old"]);
    entity["lifecycle"] = serde_json::json!({"stages": [{
        "id": "born", "onEnter": [{"kind": "dropPhysicalProp", "propTag": "AUTHOR.OLD"}]
    }]});
    let raw = wrap_pack_with_body("", &format!("[{entity}]"));
    assert_err_contains(&raw, "onEnter[0].propTag: unguarded spawnChild cycle");
}

#[test]
fn rejects_clip_cue_entering_a_spawning_stage_only_for_its_own_entity() {
    let animation = r#""animations": [{
        "id": "author.cue", "durationSec": 0.1,
        "spriteFrames": [{"col": 0, "row": 0, "durationSec": 0.1}],
        "events": [{"timeSec": 0.01, "effect": {"kind": "setStage", "stage": "birth"}}]
    }],"#;
    let mut entity = sprite_entity("author.a");
    let mut other = sprite_entity("author.b");
    other["animMap"] = serde_json::json!({"idle": "author.cue"});
    entity["lifecycle"] = serde_json::json!({"stages": [
        {"id": "initial", "minSec": 1.0},
        {"id": "birth", "onEnter": [{"kind": "spawnChild", "entity": "author.a"}]}
    ]});
    let raw = wrap_pack_with_body(animation, &format!("[{entity},{other}]"));
    assert!(parse_and_validate_pack_v3(&raw, &base_index()).is_ok());
    entity["lifecycle"]["stages"][0]["clip"] = "author.cue".into();
    let raw = wrap_pack_with_body(animation, &format!("[{entity},{other}]"));
    assert_err_contains(
        &raw,
        "stages[1].onEnter[0].entity: unguarded spawnChild cycle",
    );
    entity["lifecycle"]["stages"][0]["clip"] = serde_json::Value::Null;
    entity["behaviors"] = serde_json::json!([{
        "id": "play", "priority": 1, "when": {"kind": "always"},
        "action": {"kind": "playClipInPlace", "clip": "author.cue"}
    }]);
    entity["lifecycle"]["stages"][1]["onEnter"] = serde_json::json!([
        {"kind": "dropPhysicalProp", "propTag": "author.a"}
    ]);
    let raw = wrap_pack_with_body(animation, &format!("[{entity},{other}]"));
    assert_err_contains(
        &raw,
        "stages[1].onEnter[0].propTag: unguarded spawnChild cycle",
    );
}

#[test]
fn rejects_spawn_child_cue_cycles_when_bound_to_idle_or_initial_stage() {
    let animation = r#""animations": [{
        "id": "author.loop", "durationSec": 0.1, "loopMode": "loop",
        "spriteFrames": [{"col": 0, "row": 0, "durationSec": 0.1}],
        "events": [{"timeSec": 0.01, "effect": {"kind": "spawnChild", "entity": "author.a"}}]
    }],"#;
    let mut entity = sprite_entity("author.a");
    let raw = wrap_pack_with_body(animation, &format!("[{entity}]"));
    assert!(parse_and_validate_pack_v3(&raw, &base_index()).is_ok());
    let cycle = "animations[0].events[0].effect.entity: unguarded spawnChild cycle";
    entity["animMap"] = serde_json::json!({"idle": "author.loop"});
    let raw = wrap_pack_with_body(animation, &format!("[{entity}]"));
    assert_err_contains(&raw, cycle);

    entity["animMap"] = serde_json::json!({});
    entity["lifecycle"] = serde_json::json!({"stages": [{"id": "born", "clip": "author.loop"}]});
    let raw = wrap_pack_with_body(animation, &format!("[{entity}]"));
    assert_err_contains(&raw, cycle);
}

#[test]
fn rejects_tag_overflow_in_declarations_and_socket_filters() {
    let base = base_index();
    let mut tags: Vec<_> = (0..256)
        .map(|i| serde_json::json!({"id": format!("tag{i}")}))
        .collect();
    let mut entity = sprite_entity("author.a");
    entity["sockets"] =
        serde_json::json!([{"id": "seat", "kind": "seat", "acceptsTags": ["tag255"]}]);
    let declarations = format!(r#""tags": {},"#, serde_json::json!(tags));
    let raw = wrap_pack_with_body(&declarations, &format!("[{entity}]"));
    assert!(parse_and_validate_pack_v3(&raw, &base).is_ok());

    entity["sockets"][0]["acceptsTags"] = serde_json::json!(["tag256"]);
    let raw = wrap_pack_with_body(&declarations, &format!("[{entity}]"));
    assert_err_contains(&raw, "257 distinct tags exceed the limit of 256");

    tags.push(serde_json::json!({"id": "tag256"}));
    let declarations = format!(r#""tags": {},"#, serde_json::json!(tags));
    assert_err_contains(
        &wrap_pack_with_body(&declarations, "[]"),
        "cannot declare more than 256 tags",
    );
}

#[test]
fn validates_spawn_and_particle_effect_counts_at_runtime_limits() {
    let mut base = base_index();
    base.particles.insert("author.spark".into());
    let mut parent = sprite_entity("author.a");
    let child = sprite_entity("author.b");
    for (mut effect, max) in [
        (
            serde_json::json!({"kind": "spawnChild", "entity": "author.b"}),
            16,
        ),
        (
            serde_json::json!({"kind": "emitParticles", "particle": "author.spark", "speedDipS": 0}),
            24,
        ),
    ] {
        for count in [0, 1, max, max + 1] {
            effect["count"] = serde_json::json!(count);
            parent["health"] = serde_json::json!({"max": 1, "onDeath": [effect]});
            let raw = wrap_pack_with_body("", &format!("[{parent},{child}]"));
            let result = parse_and_validate_pack_v3(&raw, &base);
            if count == 0 || count > max {
                assert!(
                    result.is_err_and(|e| e.contains("health.onDeath[0].count")),
                    "{effect}"
                );
            } else {
                assert!(result.is_ok(), "{effect}: {result:?}");
            }
        }
    }
}

#[test]
fn rejects_unguarded_spawn_child_cycles_and_allows_cooldown_or_min_sec_guarded() {
    assert_err_contains(
        &wrap_pack_with_body(
            "",
            r#"[{
              "id": "author.self-fork", "category": "flora", "names": {"en": "A", "ru": "А"},
              "locomotion": { "kind": "staticAnchored" },
              "lifecycle": { "stages": [{
                "id": "born", "minSec": 0.0,
                "onEnter": [{ "kind": "spawnChild", "entity": "author.self-fork" }]
              }]},
              "visual": { "kind": "proceduralRig", "rigId": "builtin.dandelion" }
            }]"#,
        ),
        "entities[0].lifecycle.stages[0].onEnter[0].entity",
    );

    assert_err_contains(
        &wrap_pack_with_body(
            "",
            r#"[
              {
                "id": "author.ping", "category": "pet", "names": {"en": "A", "ru": "А"},
                "locomotion": { "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 },
                "behaviors": [{
                  "id": "tick-fork", "priority": 10, "cooldownSec": 5.0, "maxDurationSec": 10.0,
                  "when": { "kind": "always" },
                  "action": { "kind": "roamSurface" },
                  "onTick": [{ "kind": "spawnChild", "entity": "author.pong" }]
                }],
                "visual": { "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }
              },
              {
                "id": "author.pong", "category": "pet", "names": {"en": "B", "ru": "Б"},
                "locomotion": { "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 },
                "health": { "max": 10.0, "onDeath": [{ "kind": "spawnChild", "entity": "author.ping" }] },
                "visual": { "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }
              }
            ]"#,
        ),
        "onDeath[0].entity",
    );

    let guarded = wrap_pack_with_body(
        "",
        r#"[{
          "id": "author.safe-divider", "category": "pet", "names": {"en": "A", "ru": "А"},
          "locomotion": { "kind": "walker", "walkSpeedDipS": 40.0, "runSpeedDipS": 80.0 },
          "behaviors": [{
            "id": "divide", "priority": 10, "cooldownSec": 2.0, "maxDurationSec": 10.0,
            "when": { "kind": "always" },
            "action": { "kind": "playClipInPlace", "clip": "core.songbird.idle" },
            "onComplete": [{ "kind": "spawnChild", "entity": "author.safe-divider" }]
          }],
          "visual": { "kind": "proceduralRig", "rigId": "builtin.corgi-dog" }
        }]"#,
    );
    assert!(parse_external_pack_json(&guarded, &base_index()).is_ok());
}
