//! D-2266. Copy each individual member of a pair, except its soulbond.
use card_model::{AbilityDef, Affected, Condition, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::StackKind, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Test Dusk Bird";
const CAT: &str = "Test Dusk Cat";
const PAIR: &str = "Name:Test Dusk Bird
ManaCost:0
Types:Creature Bird
PT:1/4
K:Soulbond
K:Flying
S:Mode$ Continuous | Affected$ Creature.PairedWith,Creature.Self+Paired | AddTrigger$ Echo | Description$ Text.
SVar:Echo:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Make | TriggerDescription$ Text.
SVar:Make:DB$ CopyPermanent | Defined$ Self | RemoveKeywords$ Soulbond | AddKeywords$ Haste | AtEOT$ ExileCombat
Oracle:Soulbond";
const FRIEND: &str =
    "Name:Test Dusk Cat\nManaCost:1\nTypes:Creature Cat\nPT:3/2\nK:Vigilance\nOracle:Vigilance";
const SHAPE: &str =
    "Name:Test Dusk Ox\nManaCost:3\nTypes:Creature Ox\nPT:3/5\nK:Mutate:1\nOracle:Text.";
const COPY: &str = "Name:Test Dusk Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dusk Bolt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Dusk Signal\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const TAKE: &str = "Name:Test Dusk Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(double: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PAIR, FRIEND, SHAPE, COPY, KILL, DOUBLE, TAKE], &[]),
        2266,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    if double {
        sc.card(A, Battlefield, "Test Dusk Signal");
    }
    sc.card(A, Battlefield, "Forest");
    let cat = sc.card(A, Battlefield, CAT);
    sc.cards(
        A,
        Hand,
        &[BIRD, "Test Dusk Bolt", "Test Dusk Twin", "Test Dusk Ox"],
    );
    sc.card(B, Hand, "Test Dusk Loan");
    let mut s = Script::new(sc.build());
    s.cast(BIRD).pass_all().pass_all();
    let bird = s.find(A, Battlefield, BIRD).unwrap();
    assert_eq!(s.kind(), ChoiceKind::PairCreature { source: bird });
    s.pick("pair with cat", |_, o| *o == OptionDesc::Card { card: cat });
    (s, bird, cat)
}

fn combat(s: &mut Script, bird: ObjectId, cat: ObjectId) {
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    let mut sources: Vec<_> =
        s.st.stack
            .iter()
            .map(|item| {
                let StackKind::Ability { source, .. } = item.kind else {
                    panic!()
                };
                source
            })
            .collect();
    sources.sort();
    assert_eq!(sources, [cat, bird]);
}

fn finish_combat(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    let mut hasty = Vec::new();
    for _ in 0..16 {
        match s.kind() {
            ChoiceKind::OrderTriggers => break,
            ChoiceKind::DeclareAttackers => {
                for option in s.options() {
                    if let OptionDesc::Attack { attacker, .. } = option
                        && s.st.object(*attacker).is_token
                    {
                        hasty.push(*attacker);
                    }
                }
                s.respond(Response::Pick(vec![]));
            }
            ChoiceKind::Priority => {
                s.pass_all();
            }
            kind => panic!("unexpected {kind:?}"),
        }
    }
    assert!(!hasty.is_empty());
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
}

fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}

fn assert_copy(s: &Script, id: ObjectId, pair_static: bool) {
    let c = chars(&s.st, id);
    assert!(c.has(Keyword::Haste));
    assert!(c.has(if pair_static {
        Keyword::Flying
    } else {
        Keyword::Vigilance
    }));
    assert_eq!(s.st.paired_with(id), None);
    assert!(!c.abilities.iter().any(|&i| matches!(
        s.st.catalog.ability(i),
        AbilityDef::Triggered {
            intervening_if: Some(Condition::CanPair),
            ..
        }
    )));
    assert_eq!(
        c.abilities.iter().any(|&i| matches!(
            s.st.catalog.ability(i),
            AbilityDef::Static {
                affected: Affected::Pair,
                ..
            }
        )),
        pair_static
    );
}

#[test]
fn cr_707_9_exceptions_persist_on_a_further_copy_but_the_delay_does_not() {
    let (mut s, bird, cat) = scene(false);
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(
        text.contains("has haste")
            && text.contains("loses soulbond")
            && text.contains("at end of combat"),
        "{text}"
    );
    combat(&mut s, bird, cat);
    s.pass_all().pass_all();
    let originals = tokens(&s);
    assert_eq!(originals.len(), 2);
    for &id in &originals {
        assert_copy(&s, id, s.name(id) == BIRD);
    }
    let copied_bird = *originals.iter().find(|&&id| s.name(id) == BIRD).unwrap();
    s.cast("Test Dusk Twin")
        .target_object(copied_bird)
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(tokens(&s).len(), 3);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        finish_combat(s);
        let remaining = tokens(s);
        assert_eq!(remaining.len(), 1);
        assert!(!originals.contains(&remaining[0]));
        assert_copy(s, remaining[0], true);
        assert_eq!(s.st.paired_with(bird), Some(cat));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cr_702_95e_unpairing_before_combat_removes_both_grants() {
    let (mut s, bird, cat) = scene(false);
    s.cast("Test Dusk Bolt").target_object(cat).pass_all();
    assert_eq!(s.st.paired_with(bird), None);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    assert!(s.st.stack.is_empty());
    assert!(tokens(&s).is_empty());
}

#[test]
fn cr_608_2h_the_departed_grantor_and_its_partner_still_copy_themselves() {
    let (mut s, bird, cat) = scene(false);
    combat(&mut s, bird, cat);
    s.cast("Test Dusk Bolt").target_object(bird).pass_all();
    assert_eq!(s.st.paired_with(cat), None);
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    let copies = tokens(&s);
    assert_eq!(copies.len(), 2);
    for id in copies {
        assert_copy(&s, id, s.name(id) == BIRD);
    }
}

#[test]
fn cr_603_7c_the_delays_follow_all_doubled_tokens_after_a_control_change() {
    let (mut s, bird, cat) = scene(true);
    combat(&mut s, bird, cat);
    s.pass_all().pass_all();
    let copies = tokens(&s);
    assert_eq!(copies.len(), 4);
    s.pass()
        .cast("Test Dusk Loan")
        .target_object(copies[0])
        .pass_all();
    assert_eq!(chars(&s.st, copies[0]).controller, B);
    finish_combat(&mut s);
    assert!(tokens(&s).is_empty());
}

#[test]
fn cr_731_2a_the_copy_loses_soulbond_from_a_lower_component() {
    let (mut s, bird, cat) = scene(false);
    s.cast_with("Test Dusk Ox")
        .target_object(bird)
        .pay()
        .pass_all();
    s.pick("merge on top", |_, o| {
        *o == OptionDesc::Mutate { above: true }
    });
    assert_eq!(s.st.paired_with(bird), Some(cat));
    combat(&mut s, bird, cat);
    s.pass_all().pass_all();
    let ox = tokens(&s)
        .into_iter()
        .find(|&id| chars(&s.st, id).name == "Test Dusk Ox")
        .unwrap();
    assert_copy(&s, ox, true);
}

#[test]
fn reject_unimplemented_keyword_removals_and_models() {
    for bad in [
        PAIR.replace("RemoveKeywords$ Soulbond", "RemoveKeywords$ Flying"),
        PAIR.replace(
            "RemoveKeywords$ Soulbond",
            "RemoveKeywords$ Soulbond & Flying",
        ),
        PAIR.replace("Defined$ Self", "ValidTgts$ Creature"),
        PAIR.replace("Defined$ Self", "Defined$ Self | Extra$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
