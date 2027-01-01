//! D-2460. CR 111.12, 603.7c, 608.2b,h, 701.8, 707.2 and 731.3c.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    objects::MergedPart, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Shatter";
const SHATTER:&str="Name:Trial Shatter
ManaCost:X R
Types:Sorcery
A:SP$ Destroy | ValidTgts$ Artifact | TargetMin$ 0 | TargetMax$ X | RememberDestroyed$ True | SubAbility$ Rebuild | SpellDescription$ Text.
SVar:Rebuild:DB$ CopyPermanent | Defined$ Remembered | ConditionCheckSVar$ X | ConditionSVarCompare$ GE3 | PumpKeywords$ Haste | AtEOT$ Exile | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$xPaid
Oracle:Break up to X target artifacts. If X is at least three, rebuild temporary hasty copies.";
const RAM: &str = "Name:Trial Ram\nManaCost:2\nTypes:Artifact Creature Goat\nPT:2/3\nOracle:Text.";
const FOX: &str = "Name:Trial Fox\nManaCost:3\nTypes:Artifact Creature Fox\nPT:3/3\nOracle:Text.";
const WALL: &str = "Name:Trial Wall\nManaCost:3\nTypes:Artifact Creature Wall\nPT:0/3\nK:Indestructible\nOracle:Text.";
const DOUBLE: &str = "Name:Trial Twins\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const REDIRECT: &str = "Name:Trial Mist\nManaCost:1\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Banish | Description$ Text.\nSVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const COPY: &str = "Name:Trial Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Trial Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(SHATTER), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SHATTER, RAM, FOX, WALL, DOUBLE, REDIRECT, COPY, RECALL],
            &[],
        ),
        2460,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Mountain"; 6]);
    sc.card(A, Hand, NAME);
    sc
}
fn shatter(sc: Scenario, x: u32, ids: &[ObjectId]) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("up to x target artifacts")
            && text.contains("destroyed this way")
            && text.contains("haste")
            && text.contains("next end step")
            && text.contains("exile those tokens"),
        "{text}"
    );
    s.cast(NAME).x(x);
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        let indices = ids
            .iter()
            .map(|id| {
                s.options()
                    .iter()
                    .position(|o| {
                        *o == OptionDesc::Target {
                            target: Target::Object(*id),
                        }
                    })
                    .unwrap()
            })
            .collect();
        s.respond(Response::Pick(indices));
    } else {
        assert!(ids.is_empty());
    }
    s.pay();
    s
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).is_token)
        .collect()
}
#[test]
fn use_x_not_target_count_then_delay_one_exile_for_all_doubled_copies() {
    let mut sc = scene();
    let ram = sc.card(A, Battlefield, "Trial Ram");
    let fox = sc.card(B, Battlefield, "Trial Fox");
    sc.st.objects.get_mut(&ram).unwrap().tapped = true;
    sc.counters(ram, CounterKind::PlusOne, 4);
    sc.card(A, Battlefield, "Trial Twins");
    let mut s = shatter(sc, 3, &[fox, ram]);
    s.pass_all().keep_graveyard_order();
    let ids = tokens(&s);
    assert_eq!(ids.len(), 4);
    assert_eq!(
        ids.iter()
            .filter(|&&id| chars(&s.st, id).name == "Trial Ram")
            .count(),
        2
    );
    for id in ids {
        let c = chars(&s.st, id);
        assert_eq!(c.controller, A);
        assert!(c.has(Keyword::Haste));
        assert!(!s.st.object(id).tapped);
        assert_eq!(c.power, Some(if c.name == "Trial Ram" { 2 } else { 3 }));
    }
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects.len(), 4);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(tokens(g).is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn an_illegal_target_indestructible_and_a_shield_do_not_create_models() {
    let mut sc = scene();
    let ram = sc.card(A, Battlefield, "Trial Ram");
    let fox = sc.card(B, Battlefield, "Trial Fox");
    let shield = sc.card(B, Battlefield, "Trial Ram");
    let wall = sc.card(A, Battlefield, "Trial Wall");
    sc.counters(shield, CounterKind::SHIELD, 1);
    sc.card(A, Hand, "Trial Recall");
    let mut s = shatter(sc, 4, &[ram, shield, fox, wall]);
    s.cast("Trial Recall")
        .target_object(fox)
        .pass_all()
        .pass_all()
        .keep_graveyard_order();
    assert!(s.find(B, Hand, "Trial Fox").is_some());
    assert_eq!(s.st.object(shield).counters_of(CounterKind::SHIELD), 0);
    assert_eq!(s.st.object(wall).zone, Battlefield);
    assert_eq!(tokens(&s).len(), 1);
    assert_eq!(chars(&s.st, tokens(&s)[0]).name, "Trial Ram");
}
#[test]
fn a_merged_artifact_is_one_model_and_a_new_copy_inherits_neither_haste_nor_exile() {
    let mut sc = scene();
    let top = sc.card(B, Battlefield, "Trial Fox");
    let under = sc.card(B, Battlefield, "Trial Ram");
    let part = MergedPart::of(sc.st.object(under));
    sc.st.zones.battlefield.retain(|&x| x != under);
    sc.st.objects.remove(&under);
    sc.st.objects.get_mut(&top).unwrap().merged.push(part);
    sc.card(A, Hand, "Trial Echo");
    let mut s = shatter(sc, 3, &[top]);
    s.pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: top,
            zone: Graveyard
        }
    );
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(tokens(&s).len(), 1);
    let id = tokens(&s)[0];
    s.cast("Trial Echo").target_object(id).pass_all();
    assert_eq!(tokens(&s).len(), 2);
    s.pass_all().pass_all();
    assert_eq!(tokens(&s).len(), 1);
    assert!(!chars(&s.st, tokens(&s)[0]).has(Keyword::Haste));
}
#[test]
fn token_and_redirected_artifact_both_supply_battlefield_copiable_values() {
    let mut sc = scene();
    let ram = sc.card(B, Battlefield, "Trial Ram");
    let fox = sc.card(A, Battlefield, "Trial Fox");
    sc.st.objects.get_mut(&fox).unwrap().is_token = true;
    sc.card(A, Battlefield, "Trial Mist");
    let mut s = shatter(sc, 3, &[ram, fox]);
    s.pass_all();
    assert!(s.find(B, Exile, "Trial Ram").is_some());
    assert_eq!(tokens(&s).len(), 2);
}
#[test]
fn below_the_threshold_only_the_destruction_happens() {
    for x in [0, 2] {
        let mut sc = scene();
        let ram = sc.card(B, Battlefield, "Trial Ram");
        let mut s = shatter(
            sc,
            x,
            if x == 0 {
                &[]
            } else {
                std::slice::from_ref(&ram)
            },
        );
        s.pass_all();
        assert!(tokens(&s).is_empty() && s.st.delayed.is_empty());
        assert_eq!(s.find(B, Graveyard, "Trial Ram").is_some(), x > 0);
    }
}
#[test]
fn unsupported_memory_and_cost_shapes_stay_blocked() {
    for bad in [
        SHATTER.replace("TargetMin$ 0", "TargetMin$ 1"),
        SHATTER.replace("ConditionCheckSVar$ X", "ConditionCheckSVar$ Y"),
        SHATTER.replace("GE3", "LE3"),
        SHATTER.replace("PumpKeywords", "AddKeywords"),
        SHATTER.replace("AtEOT$ Exile", "AtEOT$ Sacrifice"),
        SHATTER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
