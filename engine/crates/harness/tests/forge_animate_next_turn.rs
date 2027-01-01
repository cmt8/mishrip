//! D-1045. The recipients of an animation are fixed for the duration.
use card_model::{CardType, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    mana::ManaType as M, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WAND: &str = "Name:Test Hill Wand\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Animate | Cost$ T | ValidTgts$ Land.YouCtrl | TargetMin$ 0 | TargetMax$ 1 | Power$ 4 | Toughness$ 5 | Types$ Creature,Elemental | Keywords$ Vigilance & Haste | Duration$ UntilYourNextTurn | SpellDescription$ Text.\nOracle:Up to one target land you control becomes a creature.";
const RESET: &str = "Name:Test Quiet Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BEAST: &str =
    "Name:Test Gale Hawk\nManaCost:0\nTypes:Creature Bird\nPT:2/3\nK:Flying\nOracle:Text.";
const SONG: &str = "Name:Test Spring Lesson\nManaCost:0\nTypes:Instant\n\
 A:SP$ AnimateAll | ValidCards$ Creature.YouCtrl | Abilities$ Colors | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
 SVar:Colors:AB$ Mana | Cost$ T | Produced$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Sharp Hail\nManaCost:0\nTypes:Instant\n\
 A:SP$ AnimateAll | ValidCards$ Creature.OppCtrl | RemoveKeywords$ Flying | Duration$ UntilYourNextTurn | SpellDescription$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Stir the Forests\nManaCost:0\nTypes:Instant\n\
 A:SP$ AnimateAll | ValidCards$ Land.YouCtrl | Power$ 2 | Toughness$ 4 | Types$ Creature,Elemental | Keywords$ Reach & Haste | Duration$ UntilYourNextTurn | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WAND, RESET, BEAST, SONG, STORM, RISE], &[]),
        1045,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..96 {
        if s.kind() == ChoiceKind::Priority
            && s.st.turn.active == p
            && s.st.turn.step == Step::Upkeep
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("missing upkeep");
}

#[test]
fn an_optional_land_target_stays_a_land_after_the_source_leaves() {
    for pick in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, "Test Hill Wand");
        let id = sc.card(A, Battlefield, "Forest");
        sc.card(B, Battlefield, "Island");
        sc.card(A, Hand, "Test Quiet Break");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Up to one target land you control becomes a 4/5 Elemental creature")
                && text.contains("until your next turn"),
            "{text}"
        );
        s.activate("Test Hill Wand");
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 1);
        if pick {
            s.target_object(id);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all()
            .cast("Test Quiet Break")
            .target_object(source)
            .pass_all();
        assert!(!s.st.objects.contains_key(&source));
        upkeep(&mut s, B);
        let c = chars(&s.st, id);
        assert_eq!(c.is(CardType::Creature), pick);
        assert!(c.is(CardType::Land) && c.has_subtype("Forest"));
        assert_eq!(c.has_subtype("Elemental"), pick);
        assert_eq!(c.has(Keyword::Haste) && c.has(Keyword::Vigilance), pick);
        assert_eq!(c.power, pick.then_some(4));
        s.st = load_json(&save_json(&s.st)).unwrap();
        upkeep(&mut s, A);
        let c = chars(&s.st, id);
        assert!(
            !c.is(CardType::Creature) && !c.has_subtype("Elemental") && !c.has(Keyword::Vigilance)
        );
        assert!(c.is(CardType::Land) && c.has_subtype("Forest"));
    }
}
#[test]
fn a_granted_mana_ability_skips_later_creatures_and_expires_before_upkeep() {
    let mut sc = scene();
    let bird = sc.card(A, Battlefield, "Test Gale Hawk");
    let other = sc.card(B, Battlefield, "Test Gale Hawk");
    sc.cards(
        A,
        Hand,
        &["Test Spring Lesson", "Test Sharp Hail", "Test Gale Hawk"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Lesson")
        .pass_all()
        .cast("Test Sharp Hail")
        .pass_all()
        .cast("Test Gale Hawk")
        .pass_all();
    let granted = |s: &Script, id| chars(&s.st, id).abilities.len();
    assert_eq!(granted(&s, bird), 1);
    assert_eq!(granted(&s, other), 0);
    let later = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != bird && id != other)
        .unwrap();
    assert_eq!(granted(&s, later), 0);
    assert!(chars(&s.st, bird).has(Keyword::Flying));
    let choices = s
        .options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::TapForMana{source,..} if *source==bird))
        .count();
    assert_eq!(choices, 5);
    s.tap("Test Gale Hawk", M::Blue);
    assert_eq!(s.st.player(A).mana_pool.amounts[M::Blue.index()], 1);
    upkeep(&mut s, B);
    assert_eq!(granted(&s, bird), 1);
    assert!(!chars(&s.st, other).has(Keyword::Flying));
    upkeep(&mut s, A);
    assert!(chars(&s.st, other).has(Keyword::Flying));
    assert_eq!(granted(&s, bird), 0);
}
#[test]
fn an_untargeted_group_excludes_later_lands() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Forest");
    let opponent = sc.card(B, Battlefield, "Forest");
    let later = sc.card(A, Hand, "Forest");
    sc.card(A, Hand, "Test Stir the Forests");
    let mut s = Script::new(sc.build());
    s.cast("Test Stir the Forests")
        .pass_all()
        .pick("later land", |_, o| {
            *o == OptionDesc::PlayLand { card: later }
        });
    let creature_count = |s: &Script| {
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| chars(&s.st, id).is(CardType::Creature))
            .count()
    };
    assert_eq!(creature_count(&s), 1);
    assert!(!chars(&s.st, opponent).has(Keyword::Reach));
    upkeep(&mut s, B);
    let c = chars(&s.st, id);
    assert_eq!(c.toughness, Some(4));
    assert!(c.has(Keyword::Reach) && c.has_subtype("Elemental") && c.has_subtype("Forest"));
    upkeep(&mut s, A);
    assert_eq!(creature_count(&s), 0);
}
#[test]
fn other_durations_and_unsupported_recipient_scopes_remain_blocked() {
    for bad in [
        WAND.replace("UntilYourNextTurn", "UntilTheirNextTurn"),
        STORM.replace("Creature.OppCtrl", "Creature | ValidTgts$ Player"),
        SONG.replace(
            "UntilYourNextTurn",
            "UntilYourNextTurn | LeaveBattlefield$ Exile",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1366. A granted activated ability uses the recipient as source.
#[test]
fn an_explicit_end_of_turn_fight_grant_expires_and_excludes_a_later_creature() {
    let duel="Name:Test Duel Lesson
ManaCost:0
Types:Instant
A:SP$ AnimateAll | ValidCards$ Creature.YouCtrl | Abilities$ Duel | Duration$ UntilEndOfTurn | SpellDescription$ Text.
SVar:Duel:AB$ Fight | Cost$ 1 | Defined$ Self | ValidTgts$ Creature.YouDontCtrl | SpellDescription$ Text.
Oracle:Creatures you control gain a fight ability until end of turn.";
    assert!(!forge_test_blockers(&duel.replace("UntilEndOfTurn", "UntilEndOfCombat")).is_empty());
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[duel, BEAST], &[]),
        1366,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 3);
    }
    let bird = sc.card(A, Battlefield, "Test Gale Hawk");
    let elf = sc.card(B, Battlefield, "Test Elf");
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Duel Lesson", "Test Gale Hawk"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Duel Lesson")
        .pass_all()
        .cast("Test Gale Hawk")
        .pass_all();
    let can_fight = |s: &Script| {
        s.options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::ActivateAbility { source, .. } => Some(*source),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(can_fight(&s), vec![bird]);
    s.activate("Test Gale Hawk");
    assert_eq!(s.options().len(), 1);
    s.target_object(elf).pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Elf").is_some());
    assert_eq!(s.st.object(bird).damage_marked, 1);
    assert_eq!(chars(&s.st, bird).abilities.len(), 1);
    upkeep(&mut s, B);
    assert_eq!(chars(&s.st, bird).abilities.len(), 0);
}
