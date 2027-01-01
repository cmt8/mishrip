//! D-428. See docs/rules-notes/d428-devour.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Feast Mold";
const MOLD:&str="Name:Test Feast Mold
ManaCost:0
Types:Creature Fungus
PT:2/2
K:Devour:2
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Spread | TriggerDescription$ Text.
SVar:Spread:DB$ Token | TokenAmount$ X | TokenScript$ test_spore | TokenOwner$ You
SVar:X:Count$CardCounters.P1P1
Oracle:Text.";
const CAT: &str =
    "Name:Test Young Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nK:Shroud\nOracle:Shroud";
const FOOD: &str = "Name:Test Snack\nManaCost:0\nTypes:Artifact Food\nOracle:";
const RELIC: &str = "Name:Test Bell\nManaCost:0\nTypes:Artifact\nOracle:";
const COPY: &str = "Name:Test Mirror Bloom\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Breeder\nManaCost:0\nTypes:Creature Beast\nPT:2/2\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[card, CAT, FOOD, RELIC, COPY, DOUBLE],
            &[(
                "test_spore",
                "Name:Test Spore\nManaCost:no cost\nTypes:Creature Fungus\nPT:1/1\nOracle:",
            )],
        ),
        428,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn counters(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}
fn play(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s
}
fn options(s: &Script) -> Vec<ObjectId> {
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    assert_eq!(s.who(), A);
    assert!(matches!(s.decision().prim,Primitive::PickN{min:0,max} if max==s.options().len()));
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Card { card } => *card,
            _ => panic!("expected a permanent"),
        })
        .collect()
}
#[test]
fn cr_702_82a_select_any_number_then_resume_and_grow() {
    let mut sc = scene(MOLD);
    let own = sc.cards(
        A,
        Battlefield,
        &["Test Young Cat", "Test Young Cat", "Test Young Cat"],
    );
    sc.card(B, Battlefield, "Test Young Cat");
    sc.card(A, Battlefield, "Test Snack");
    let mut s = play(sc);
    assert_eq!(options(&s), own);
    assert!(s.find(A, Battlefield, NAME).is_none());
    assert!(chars(&s.st, own[0]).has(Keyword::Shroud));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick(vec![0, 2])).keep_graveyard_order();
        assert_eq!(g.st.zones.graveyards[A.index()].len(), 2);
        assert!(g.st.zones.battlefield.contains(&own[1]));
        let mold = g.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(g.st.card_def(mold)).join(" ");
        assert!(
            text.contains("Devour 2") && text.contains("sacrifice any number of creatures"),
            "{text}"
        );
        assert_eq!(counters(g, mold), 4);
        assert_eq!(chars(&g.st, mold).power, Some(6));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    for _ in 0..80 {
        if s.st.turn.active == A
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            s.pass_all();
            assert_eq!(
                s.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| s.st.object(id).is_token)
                    .count(),
                4
            );
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missed upkeep");
}
#[test]
fn cr_702_82a_zero_is_legal_and_no_prompt_without_eligible_permanents() {
    for offer in [false, true] {
        let mut sc = scene(MOLD);
        if offer {
            sc.card(A, Battlefield, "Test Young Cat");
        }
        let mut s = play(sc);
        if offer {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.zones.graveyards[A.index()].is_empty());
        assert_eq!(counters(&s, s.find(A, Battlefield, NAME).unwrap()), 0);
    }
}
#[test]
fn cr_616_1_recheck_the_counter_doubler_after_the_sacrifice() {
    for (victim, n) in [(0, 2), (1, 4)] {
        let mut sc = scene(MOLD);
        sc.cards(A, Battlefield, &["Test Breeder", "Test Young Cat"]);
        let mut s = play(sc);
        s.respond(Response::Pick(vec![victim]));
        assert_eq!(counters(&s, s.find(A, Battlefield, NAME).unwrap()), n);
    }
}
#[test]
fn cr_702_82c_filter_permanents_by_quality() {
    for (quality, valid) in [
        ("Land", vec![0]),
        ("Food", vec![2]),
        ("Artifact", vec![1, 2]),
    ] {
        let mut sc = scene(&MOLD.replace("Devour:2", &format!("Devour:3:{quality}")));
        let ids = sc.cards(
            A,
            Battlefield,
            &["Forest", "Test Bell", "Test Snack", "Test Young Cat"],
        );
        sc.cards(B, Battlefield, &["Forest", "Test Snack"]);
        let mut s = play(sc);
        assert_eq!(
            options(&s),
            valid.iter().map(|&i| ids[i]).collect::<Vec<_>>()
        );
        s.respond(Response::Pick(vec![0]));
        assert_eq!(counters(&s, s.find(A, Battlefield, NAME).unwrap()), 3);
    }
}
#[test]
fn cr_707_2_a_token_copy_devours_for_itself() {
    let mut sc = scene(MOLD);
    sc.card(A, Hand, "Test Mirror Bloom");
    let mut s = play(sc);
    let mold = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Mirror Bloom")
        .target_object(mold)
        .pay()
        .pass_all();
    assert_eq!(options(&s), vec![mold]);
    s.respond(Response::Pick(vec![0]));
    let token = s.st.zones.battlefield[0];
    assert!(s.st.object(token).is_token);
    assert_eq!(counters(&s, token), 2);
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn cr_509_1b_another_named_variable_can_read_the_power_after_devouring() {
    let eater=MOLD.replace("Devour:2","Devour:3:Food\nS:Mode$ CantBlockBy | ValidAttacker$ Creature.Self | ValidBlocker$ Creature.powerLTY | Description$ Text.\nSVar:Y:Count$CardPower\nK:Haste");
    for eat in [true, false] {
        let mut sc = scene(&eater);
        sc.card(A, Battlefield, "Test Snack");
        sc.card(B, Battlefield, "Test Breeder");
        let mut s = play(sc);
        s.respond(Response::Pick(if eat { vec![0] } else { vec![] }));
        s.pass_all().pass_all();
        s.pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }))
            .pass_all();
        assert_eq!(s.kind() == ChoiceKind::DeclareBlockers, !eat);
    }
    assert!(
        !forge_test_blockers(&eater.replace("Y:Count$CardPower", "Y:Count$CardToughness"))
            .is_empty()
    );
}
#[test]
fn invalid_numbers_and_unsupported_qualities_stay_blocked() {
    for bad in ["X", "0", "2:Land:Food", "2:Opponent", "2:Food.Other"] {
        assert!(
            !forge_test_blockers(&MOLD.replace("Devour:2", &format!("Devour:{bad}"))).is_empty(),
            "{bad}"
        );
    }
}
