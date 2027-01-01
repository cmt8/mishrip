//! D-1795. Observe artifact mana at payment and grant on the stack.
use card_model::Keyword;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, mana::ManaType::Green,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Name:Test Night Gate\nManaCost:2\nTypes:Creature Bird\nPT:1/3\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self,Creature.Other+YouCtrl+withFlash,Creature.Other+YouCtrl+withHaste | Execute$ Reward | TriggerDescription$ Text.\n\
SVar:Reward:DB$ Draw\n\
S:Mode$ Continuous | Affected$ Card.wasCastByYou+CastSa Spell.ManaFromArtifact | AffectedZone$ Stack | AddKeyword$ Split second | Description$ Text.\nOracle:Text.";
const LAMP: &str = "Name:Test Night Lamp\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const FINCH: &str = "Name:Test Night Finch\nManaCost:G\nTypes:Creature Bird\nPT:1/1\nOracle:";
const SONG: &str = "Name:Test Night Song\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PAUSE: &str = "Name:Test Daybreak\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Echo Gate\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | Execute$ Repeat | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Repeat:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\nOracle:Copy it. You may choose new targets for the copy.";
const CAST: &str = "Name:Test Mist Gate\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Choose | TriggerDescription$ Text.\n\
SVar:Choose:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | DefinedPlayer$ You | ValidTgts$ Creature.YouOwn | TargetMin$ 0 | TargetMax$ 1 | ChangeNum$ 1 | RememberChanged$ True | SubAbility$ Copy\n\
SVar:Copy:DB$ Play | Defined$ Remembered | Controller$ You | ValidSA$ Spell | CopyCard$ True | Optional$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile up to one target creature card from your graveyard and copy it. You may cast the copy.";
const CLEAR: &str = "Name:Test Day Sweep\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(host: &str, more: &[&str]) -> Scenario {
    let mut scripts = vec![host, LAMP, FINCH, SONG, PAUSE, COPY, CAST, CLEAR];
    scripts.extend_from_slice(more);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &[]),
        1795,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
        sc.card(p, Hand, "Test Daybreak");
    }
    sc.card(A, Battlefield, "Test Night Lamp");
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_106_3_and_601_2h_choose_actual_payment_after_sacrificing_the_artifact() {
    for paid in [false, true] {
        let mut sc = scene(HOST, &[]);
        sc.cards(A, Battlefield, &["Test Night Gate", "Forest"]);
        sc.cards(A, Hand, &["Test Night Finch"; 2]);
        let mut s = Script::new(sc.build());
        s.tap("Test Night Lamp", Green)
            .tap("Forest", Green)
            .cast("Test Night Finch");
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Allocate(if paid {
                vec![0, 1]
            } else {
                vec![1, 0]
            }));
            assert!(g.find(A, Graveyard, "Test Night Lamp").is_some());
            assert_eq!(
                chars(&g.st, g.st.stack[0].id).has(Keyword::SplitSecond),
                paid
            );
            assert_eq!(g.can_cast("Test Daybreak"), !paid);
            g.pass();
            assert_eq!(g.can_cast("Test Daybreak"), !paid);
            g.pass();
            assert!(
                !chars(&g.st, g.find(A, Battlefield, "Test Night Finch").unwrap())
                    .has(Keyword::SplitSecond)
            );
            g.cast("Test Night Finch");
            assert_eq!(
                chars(&g.st, g.st.stack[0].id).has(Keyword::SplitSecond),
                !paid
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn cr_611_3b_the_grant_ends_when_its_source_leaves_even_with_the_spell_pending() {
    let host=HOST.replace("Oracle:Text.","T:Mode$ SpellCast | ValidCard$ Instant | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Leave | TriggerDescription$ Text.\nSVar:Leave:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Defined$ Self\nOracle:Text.");
    let mut sc = scene(&host, &[]);
    sc.card(A, Battlefield, "Test Night Gate");
    sc.card(A, Hand, "Test Night Song");
    let mut s = Script::new(sc.build());
    s.cast("Test Night Song").tap("Test Night Lamp", Green);
    assert_eq!(s.st.stack.len(), 2);
    assert!(!s.can_cast("Test Daybreak"));
    s.pass_all();
    assert!(s.find(A, Exile, "Test Night Gate").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.can_cast("Test Daybreak"));
}

#[test]
fn cr_707_10_copying_a_spell_has_no_cast_or_payment() {
    for owner in [A, B] {
        let mut sc = scene(HOST, &[]);
        sc.card(owner, Battlefield, "Test Night Gate");
        sc.card(A, Battlefield, "Test Echo Gate");
        sc.card(A, Hand, "Test Night Song");
        let mut s = Script::new(sc.build());
        s.cast("Test Night Song")
            .tap("Test Night Lamp", Green)
            .pass_all();
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(
            chars(&s.st, s.st.stack[0].id).has(Keyword::SplitSecond),
            owner == A
        );
        assert!(!chars(&s.st, s.st.stack[1].id).has(Keyword::SplitSecond));
    }
}

#[test]
fn cr_707_12_a_paid_cast_of_a_card_copy_does_qualify() {
    let mut sc = scene(HOST, &[]);
    sc.cards(A, Battlefield, &["Test Night Gate", "Test Mist Gate"]);
    let target = sc.card(A, Graveyard, "Test Night Finch");
    sc.turn(A, Step::PostcombatMain);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .target_object(target)
        .pass_all()
        .respond(Response::Pick(vec![0]))
        .pay();
    let id = s.st.stack[0].id;
    assert!(s.st.object(id).spell_copy);
    assert!(chars(&s.st, id).has(Keyword::SplitSecond));
}

#[test]
fn cr_603_2c_a_source_with_neither_keyword_and_a_creature_with_both_each_trigger_once() {
    let fast = FINCH
        .replace("Finch", "Swift")
        .replace("Oracle:", "K:Flash\nK:Haste\nOracle:");
    let flash = FINCH
        .replace("Finch", "Owl")
        .replace("Oracle:", "K:Flash\nOracle:");
    let mut sc = scene(HOST, &[&fast, &flash]);
    sc.cards(
        A,
        Battlefield,
        &[
            "Test Night Gate",
            "Test Night Swift",
            "Test Night Finch",
            "Test Night Owl",
        ],
    );
    sc.card(B, Battlefield, "Test Night Swift");
    sc.card(A, Hand, "Test Day Sweep");
    let mut s = Script::new(sc.build());
    s.cast("Test Day Sweep").pass_all().keep_graveyard_order();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1, 2]));
    }
    assert_eq!(s.st.stack.len(), 3);
    for _ in 0..3 {
        s.pass_all();
    }
    assert_eq!(engine_core::player_view(&s.st, A).hand.len(), 4);
}

#[test]
fn no_unbound_grant_or_unknown_condition() {
    assert!(forge_test_blockers(HOST).is_empty());
    for bad in [
        HOST.replace("wasCastByYou", "YouCtrl"),
        HOST.replace("FromArtifact", "FromCreature"),
        HOST.replace("Zone$ Stack", "Zone$ Hand"),
        HOST.replace("Split second", "Flash"),
        HOST.replace("withFlash", "withUnclear"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
