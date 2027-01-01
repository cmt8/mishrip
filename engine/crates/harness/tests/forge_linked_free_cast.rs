//! D-1201. See docs/rules-notes/d1201-linked-free-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Glass Throne";
const STUDY: &str = "Test Glass Study";
const MOON: &str = "Test Glass Moon";

const HOST: &str = "Name:Test Glass Throne\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Vault | TriggerDescription$ Text.\n\
 SVar:Vault:DB$ Dig | Defined$ Targeted | DigNum$ 1 | ChangeNum$ All | ValidTgts$ Opponent | RememberChanged$ True | DestinationZone$ Exile | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | Duration$ Permanent | StaticAbilities$ Paid | RememberObjects$ RememberedCard | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
 SVar:Paid:Mode$ Continuous | MayPlay$ True | AffectedZone$ Exile | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Regal\n\
 SVar:Regal:DB$ Effect | Duration$ UntilEndOfTurn | RememberObjects$ ValidExile Card.ExiledWithSource+nonLand | ConditionCheckSVar$ Seat | ConditionSVarCompare$ GE1 | StaticAbilities$ Free\n\
 SVar:Seat:Count$Monarch.1.0\n\
 SVar:Free:Mode$ Continuous | MayPlayLimit$ 1 | MayPlay$ True | AffectedZone$ Exile | Affected$ Card.IsRemembered+nonLand | MayPlayWithoutManaCost$ True | Description$ Text.\n\
 Oracle:Here mana of any type can be spent. A ruler can cast a spell from among cards exiled with this vault.";
const CLAIM: &str = "Name:Test Glass Crown\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Glass Echo\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Card,Emblem | TargetType$ Triggered.YouCtrl | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const RESEARCH: &str = "Name:Test Glass Study\nManaCost:C U\nTypes:Instant\nA:SP$ Draw | SpellDescription$ Text.\nOracle:Text.";
const DREAM: &str = "Name:Test Glass Moon\nManaCost:4 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Glass Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
const LOSE: &str = "Name:Test Glass Loss\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 50 | Defined$ You\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, CLAIM, MIRROR, RESEARCH, DREAM, BREAK, LOSE], &[]),
        1201,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(C, Step::End);
    sc.cards(A, Battlefield, &[NAME, "Test Glass Echo"]);
    sc.cards(
        A,
        Hand,
        &["Test Glass Crown", "Test Glass Crown", "Test Glass Crack"],
    );
    sc
}
fn upkeep(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::Target {
            target: Target::Player(A)
        }
    )));
    s.target_player(B);
    s
}
fn crown(s: &mut Script, who: PlayerId) {
    s.cast("Test Glass Crown")
        .target_player(who)
        .pay()
        .pass_all();
    assert_eq!(s.st.monarch, Some(who));
}
fn duplicate(s: &mut Script) {
    let id = s.st.stack[0].id;
    s.activate("Test Glass Echo")
        .target_object(id)
        .pay()
        .pass_all()
        .target_player(C);
}

#[test]
fn cr_609_4b_play_a_foreign_card_using_green_for_blue_and_colorless() {
    let mut sc = scene();
    sc.card(B, Library, STUDY);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = upkeep(sc);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target opponent")
            && text.contains("may play that card")
            && text.contains("it remains in exile")
            && text.contains("the monarch")
            && text.contains("mana of any type")
            && text.contains("one spell")
            && text.contains("this turn"),
        "{text}"
    );
    s.cast("Test Glass Crack")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.can_cast(STUDY) && !s.can_cast_with(STUDY));
    crown(&mut s, A);
    assert!(!s.can_cast_with(STUDY));
    s.cast(STUDY).pay().pass_all();
    assert!(s.find(B, Graveyard, STUDY).is_some());
}

#[test]
fn cr_607_1c_and_611_2c_price_sees_other_resolutions_and_survives_loss_of_source_and_crown() {
    for early in [false, true] {
        let mut sc = scene();
        sc.card(B, Library, STUDY);
        sc.card(C, Library, MOON);
        let mut s = upkeep(sc);
        duplicate(&mut s);
        if early {
            crown(&mut s, A);
        }
        s.pass_all();
        assert_eq!(s.can_cast_with(MOON), early);
        crown(&mut s, if early { B } else { A });
        s.pass_all();
        s.cast("Test Glass Crack").target(NAME).pay().pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            assert!(g.can_cast_with(STUDY) && g.can_cast_with(MOON));
            assert!(!g.can_cast(STUDY) && !g.can_cast(MOON));
            g.cast_with(if early { STUDY } else { MOON })
                .pay()
                .pass_all();
            assert!(!g.can_cast_with(STUDY) && !g.can_cast_with(MOON));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_118_9_copied_trigger_gives_an_independent_allowance() {
    let mut sc = scene();
    sc.card(B, Library, STUDY);
    sc.card(C, Library, MOON);
    sc.card(B, Exile, MOON);
    let mut s = upkeep(sc);
    duplicate(&mut s);
    crown(&mut s, A);
    s.pass_all().pass_all();
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::CastWith { .. }))
            .count(),
        2
    );
    s.cast_with(MOON).pay().pass_all();
    assert!(!s.can_cast_with(MOON));
    s.cast_with(STUDY).pay().pass_all();
    assert!(s.find(B, Graveyard, STUDY).is_some());
}

#[test]
fn cr_305_2_land_play_does_not_spend_the_spell_allowance() {
    let mut sc = scene();
    sc.card(C, Library, MOON);
    let mut s = upkeep(sc);
    duplicate(&mut s);
    crown(&mut s, A);
    s.pass_all().pass_all();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    s.pass_all().pass_all();
    let land = s.find(B, Exile, "Forest").unwrap();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ExileChoiceLand { .. })));
    s.pick(
        "normal play",
        |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==land),
    );
    assert!(s.can_cast_with(MOON));
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
}

#[test]
fn cr_608_2b_invalid_target_does_not_give_a_price_for_previous_cards() {
    let mut sc = scene();
    sc.card(C, Library, MOON);
    sc.card(B, Hand, "Test Glass Loss");
    let mut s = upkeep(sc);
    duplicate(&mut s);
    s.pass_all();
    crown(&mut s, A);
    s.pass().cast("Test Glass Loss").pay().pass_all().pass_all();
    assert!(!s.can_cast_with(MOON));
}

#[test]
fn cr_514_2_only_the_free_price_ends_at_cleanup() {
    let mut sc = scene();
    sc.card(B, Library, STUDY);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = upkeep(sc);
    crown(&mut s, A);
    s.pass_all();
    assert!(s.can_cast(STUDY) && s.can_cast_with(STUDY));
    s.cast("Test Glass Crack").target(NAME).pay().pass_all();
    for _ in 0..24 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!s.can_cast(STUDY));
    s.pass().pass();
    assert!(s.can_cast(STUDY) && !s.can_cast_with(STUDY));
    s.cast(STUDY).pay().pass_all();
    assert!(s.find(B, Graveyard, STUDY).is_some());
}

#[test]
fn reject_unrelated_prices_conditions_and_durations() {
    for bad in [
        HOST.replace("Limit$ 1", "Limit$ 2"),
        HOST.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        HOST.replace("Card.ExiledWithSource", "Card"),
        HOST.replace("Monarch.1.0", "Monarch.0.1"),
        HOST.replace("MayPlayIgnoreType$ True", "MayPlayIgnoreType$ False"),
        HOST.replace("GE1", "EQ0"),
        HOST.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
