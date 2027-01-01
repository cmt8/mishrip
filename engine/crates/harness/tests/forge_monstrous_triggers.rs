//! D-996. See docs/rules-notes/d996-monstrous-triggers.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Ridge Sparrow\nManaCost:no cost\nTypes:Creature Bird\nColors:green\nPT:*/*\nOracle:Text.";
const MAKE: &str = "Name:Test Ridge Hawk\nManaCost:0\nTypes:Creature Bird\nPT:4/3\n\
 A:AB$ PutCounter | Cost$ X X G | Monstrosity$ X\nSVar:X:Count$xPaid\n\
 T:Mode$ BecomeMonstrous | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Nest | TriggerDescription$ Text.\n\
 SVar:Nest:DB$ Token | TokenScript$ test_sparrow | TokenPower$ K | TokenToughness$ K | TokenAmount$ K | TokenOwner$ You\n\
 SVar:K:TriggerCount$Amount\nOracle:Text.";
const SHOUT: &str = "Name:Test Ridge Jackal\nManaCost:0\nTypes:Creature Jackal\nPT:2/3\n\
 A:AB$ PutCounter | Cost$ X G | Monstrosity$ X\nSVar:X:Count$xPaid\n\
 T:Mode$ BecomeMonstrous | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Cry | TriggerDescription$ Text.\n\
 SVar:Cry:DB$ Goad | TargetMin$ 0 | TargetMax$ K | ValidTgts$ Creature.OppCtrl\n\
 SVar:K:TriggerCount$Amount\nOracle:Goad up to X target creatures your opponents control.";
const MIMIC: &str = "Name:Test Ridge Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/1\n\
 A:AB$ PutCounter | Cost$ 1 | Monstrosity$ 2\n\
 T:Mode$ BecomeMonstrous | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Copy | TriggerDescription$ Text.\n\
 SVar:Copy:DB$ CopyPermanent | Defined$ Self\nOracle:Text.";
const LOCK: &str = "Name:Test Ridge Shade\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Ridge Crystal\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Each | Description$ Text.\n\
 SVar:Each:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const KILL: &str = "Name:Test Ridge Doom\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[MAKE, SHOUT, MIMIC, LOCK, DOUBLE, KILL],
            &[("test_sparrow", BIRD)],
        ),
        996,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc.card(A, Hand, "Test Ridge Doom");
    sc
}
fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id))
}
#[test]
fn the_trigger_keeps_x_even_if_no_counters_were_placed_or_the_source_left() {
    for (other, x, counters) in [
        (None, 0, 0),
        (Some("Test Ridge Shade"), 2, 0),
        (Some("Test Ridge Crystal"), 2, 4),
    ] {
        let mut sc = game();
        if let Some(name) = other {
            sc.card(A, Battlefield, name);
        }
        let id = sc.card(A, Battlefield, "Test Ridge Hawk");
        let mut s = Script::new(sc.build());
        let catalog = &s.st.catalog;
        let text = card_model::describe::rules_text_in(s.st.card_def(id), &|key| {
            catalog.find(key).map(|t| catalog.get(t))
        })
        .join(" ");
        assert!(
            text.contains("becomes monstrous") && text.contains("X/X"),
            "{text}"
        );
        s.activate("Test Ridge Hawk").x(x).pay().pass_all();
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), counters);
        assert_eq!(hits(&s, id), 1);
        assert_eq!(s.st.stack[0].x, x);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.cast("Test Ridge Doom")
                .target_object(id)
                .pass_all()
                .pass_all();
            let tokens: Vec<_> =
                g.st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|i| g.st.object(*i).is_token)
                    .collect();
            assert_eq!(tokens.len(), x as usize);
            for token in tokens {
                let c = chars(&g.st, token);
                assert_eq!((c.power, c.toughness), (Some(x as i32), Some(x as i32)));
            }
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn optional_targets_use_the_original_x_and_recheck_legality_separately() {
    let mut sc = game();
    let id = sc.card(A, Battlefield, "Test Ridge Jackal");
    let ids = sc.cards(B, Battlefield, &["Test Ridge Crab"; 3]);
    sc.card(A, Battlefield, "Test Ridge Crystal");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("goad up to X target creatures"), "{text}");
    s.activate("Test Ridge Jackal").x(2).pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(s.options().len(), 3);
    for bad in [vec![1, 1], vec![0, 1, 2]] {
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(bad)).is_err());
        assert_eq!(s.st.state_hash(), before);
    }
    s.respond(Response::Pick(vec![0, 2]))
        .cast("Test Ridge Doom")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert!(s.st.object(ids[1]).goaded.is_empty());
    assert_eq!(s.st.object(ids[2]).goaded, [A]);
    s.activate("Test Ridge Jackal").x(1).pay().pass_all();
    assert_eq!(hits(&s, id), 1);
    assert!(s.st.stack.is_empty());
}
#[test]
fn token_copies_start_without_the_designation_or_counters() {
    let mut sc = game();
    let id = sc.card(A, Battlefield, "Test Ridge Crab");
    let mut s = Script::new(sc.build());
    s.activate("Test Ridge Crab").pay().pass_all().pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|i| s.st.object(*i).is_token)
            .unwrap();
    assert_eq!(s.st.object(id).monstrosity, Some(2));
    assert_eq!(s.st.object(token).monstrosity, None);
    assert!(s.st.object(token).counters.is_empty());
    s.pick(
        "activate copy",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==token),
    )
    .pay()
    .pass_all();
    assert_eq!(s.st.object(token).monstrosity, Some(2));
    assert_eq!(hits(&s, token), 1);
    assert_eq!(hits(&s, id), 1);
}
#[test]
fn unsupported_events_and_unrelated_amounts_are_blocked() {
    for bad in [
        SHOUT.replace("Card.Self", "Creature"),
        SHOUT.replace("Battlefield", "Graveyard"),
        SHOUT.replace("TriggerCount$Amount", "TriggerCount$DamageAmount"),
        SHOUT.replace("Monstrosity$ X", "Monstrosity$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
