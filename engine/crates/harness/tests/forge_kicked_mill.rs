//! D-798. CR 601.2b, 608.2b–h, 701.17, 701.23, 702.33 (2026-11-06).
use card_model::{OptionalCostKind::Kicker, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MILL: &str = "Name:Test Wave\nManaCost:0\nTypes:Sorcery\nK:Kicker:1\n\
 A:SP$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Drain | SpellDescription$ Text.\n\
 SVar:Drain:DB$ Mill | Defined$ Player.IsRemembered | NumCards$ 3 | ConditionCheckSVar$ Paid | ConditionSVarCompare$ EQ0 | SubAbility$ Half\n\
 SVar:Half:DB$ Mill | Defined$ Player.IsRemembered | NumCards$ Count | Condition$ Kicked\n\
 SVar:Count:PlayerCountRemembered$CardsInLibrary/HalfUp\nSVar:Paid:Count$TimesKicked\nOracle:Text.";
const SEARCH: &str = "Name:Test Trail\nManaCost:0\nTypes:Sorcery\nK:Kicker:1\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Land.Basic | ConditionCheckSVar$ Paid | ConditionSVarCompare$ EQ0 | SubAbility$ More | SpellDescription$ Text.\n\
 SVar:More:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ EACH Land.Basic & Shrine | ConditionCheckSVar$ Paid | ConditionSVarCompare$ EQ1 | SubAbility$ Life\n\
 SVar:Life:DB$ GainLife | LifeAmount$ 3\nSVar:Paid:Count$TimesKicked\nOracle:Reveal the cards you find. Put them into your hand and shuffle.";
const RAISE: &str = "Name:Test Revival\nManaCost:0\nTypes:Sorcery\nK:Kicker:1\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SubAbility$ Gain | SpellDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ Value | SubAbility$ Loss | Condition$ Kicked\n\
 SVar:Loss:DB$ LoseLife | LifeAmount$ Value | ConditionCheckSVar$ Paid | ConditionSVarCompare$ EQ0 | SubAbility$ Away\n\
 SVar:Away:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\n\
 SVar:Value:Targeted$CardManaCost\nSVar:Paid:Count$TimesKicked\nOracle:Text.";
const SHRINE: &str = "Name:Test Shrine\nManaCost:2\nTypes:Enchantment Shrine\nOracle:";
const BEAST: &str = "Name:Test Beast\nManaCost:4\nTypes:Creature Beast\nPT:2/2\nOracle:";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spell, SHRINE, BEAST], &[]),
        798,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 18);
    sc.library(B, "Island", 7);
    sc.library(C, "Island", 10);
    sc.card(A, Battlefield, "Forest");
    sc
}

fn kick(s: &mut Script, paid: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    s.pick("kick", |_, o| {
        if paid {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
}

#[test]
fn cr_608_2h_round_each_opponents_library_separately_and_ignore_the_caster() {
    for paid in [false, true] {
        let mut sc = scene(MILL);
        let spell = sc.card(A, Hand, "Test Wave");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("each opponent mills half their library, rounded up"),
            "{text}"
        );
        s.cast("Test Wave");
        kick(&mut s, paid);
        s.pay().pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        for (p, n) in [(B, 4), (C, 5)] {
            let count = if paid { n } else { 3 };
            if s.kind() == ChoiceKind::OrderGraveyard {
                assert_eq!((s.who(), s.options().len()), (p, count));
                s.respond(Response::Order((0..count).collect()));
            }
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.list(Library, A).len(), 18);
        assert_eq!(
            s.st.zones.list(Graveyard, B).len(),
            if paid { 4 } else { 3 }
        );
        assert_eq!(
            s.st.zones.list(Graveyard, C).len(),
            if paid { 5 } else { 3 }
        );
    }
}

#[test]
fn cr_701_23_only_one_search_and_shuffle_then_the_unconditional_gain() {
    for paid in [false, true] {
        let mut sc = scene(SEARCH);
        sc.card(A, Hand, "Test Trail");
        sc.card(A, Library, "Test Shrine");
        let mut s = Script::new(sc.build());
        s.cast("Test Trail");
        kick(&mut s, paid);
        s.pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 18 + usize::from(paid));
        s.pick(
            "land",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"),
        );
        if paid {
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0]));
        }
        assert!(s.find(A, Hand, "Forest").is_some());
        assert_eq!(s.find(A, Hand, "Test Shrine").is_some(), paid);
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(s.st.player(A).life, 43);
    }
}

#[test]
fn cr_608_2h_adjust_life_once_using_the_departed_graveyard_card() {
    for paid in [false, true] {
        let mut sc = scene(RAISE);
        sc.card(A, Hand, "Test Revival");
        let creature = sc.card(A, Graveyard, "Test Beast");
        let mut s = Script::new(sc.build());
        s.cast("Test Revival");
        kick(&mut s, paid);
        s.target_object(creature).pay().pass_all();
        assert!(s.find(A, Battlefield, "Test Beast").is_some());
        assert!(s.find(A, Exile, "Test Revival").is_some());
        assert_eq!(s.st.player(A).life, if paid { 44 } else { 36 });
    }
}

#[test]
fn unsupported_player_arithmetic_and_unlinked_costs_stay_blocked() {
    for bad in [
        MILL.replace("HalfUp", "Unknown"),
        MILL.replace("K:Kicker:1\n", ""),
        MILL.replace("RepeatPlayers$ Player.Opponent", "RepeatPlayers$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

// D-665. Untargeted destruction before an optional group of mill targets.
const TIDE: &str = "Name:Test Last Tide\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DestroyAll | ValidCards$ Creature | SubAbility$ Select | SpellDescription$ Text.\n\
SVar:Select:DB$ Pump | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ Seats | SubAbility$ Each\n\
SVar:Each:DB$ RepeatEach | RepeatPlayers$ Targeted | RepeatSubAbility$ Erase\n\
SVar:Erase:DB$ Mill | Defined$ Remembered | NumCards$ N\n\
SVar:N:Count$ValidLibrary Card.RememberedPlayerOwn/HalfDown\nSVar:Seats:PlayerCountPlayers$Amount\nOracle:Text.";
const VEIL: &str = "Name:Test Dry Shelter\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
#[test]
fn destroy_once_then_mill_only_legal_targets_by_their_individual_sizes() {
    use engine_core::stack::Target;
    for (seats, hide, resolves) in [
        (vec![], false, true),
        (vec![B], true, false),
        (vec![B, C], true, true),
        (vec![C, B, A], false, true),
    ] {
        let mut sc = Scenario::new(
            GameConfig::free_for_all(3),
            forge_test_catalog(&[TIDE, VEIL, BEAST], &[]),
            665,
        );
        sc.turn(A, Step::PrecombatMain);
        for (p, n) in [(A, 1), (B, 7), (C, 10)] {
            sc.library(p, "Forest", n);
            sc.card(p, Battlefield, "Test Beast");
        }
        sc.card(B, Hand, "Test Dry Shelter");
        let card = sc.card(A, Hand, "Test Last Tide");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("any number of target players") && text.contains("rounded down"),
            "{text}"
        );
        s.cast("Test Last Tide");
        let indexes = seats
            .iter()
            .map(|&p| {
                s.options()
                    .iter()
                    .position(|o| {
                        *o == OptionDesc::Target {
                            target: Target::Player(p),
                        }
                    })
                    .unwrap()
            })
            .collect();
        s.respond(Response::Pick(indexes));
        if hide {
            s.pass().cast("Test Dry Shelter").pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        for _ in 0..3 {
            if s.kind() != ChoiceKind::OrderGraveyard {
                break;
            }
            s.respond(Response::Order((0..s.options().len()).collect()));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        for (p, n) in [(A, 1usize), (B, 7), (C, 10)] {
            assert_eq!(s.find(p, Graveyard, "Test Beast").is_some(), resolves);
            let milled = if seats.contains(&p) && !(hide && p == B) {
                n / 2
            } else {
                0
            };
            assert_eq!(s.st.zones.list(Library, p).len(), n - milled);
        }
    }
}
#[test]
fn reject_different_targeting_or_library_owner() {
    for bad in [
        TIDE.replace("TargetMin$ 0", "TargetMin$ 1"),
        TIDE.replace("PlayerCountPlayers", "PlayerCountOpponents"),
        TIDE.replace("RepeatPlayers$ Targeted", "RepeatPlayers$ Player"),
        TIDE.replace("Card.RememberedPlayerOwn", "Card.YouOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
