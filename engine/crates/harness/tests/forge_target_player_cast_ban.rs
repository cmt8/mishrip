//! D-869. CR 601.3, 602.5, 608.2 and 611.2. Invented cards only.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const WHISPER: &str = "Name:Test Whisper\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const LYNX: &str = "Name:Test Lynx\nManaCost:0\nTypes:Creature Cat\nPT:3/2\nOracle:";
const HUSH: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\nK:Kicker:U\n\
    A:SP$ Effect | ValidTgts$ Player | RememberObjects$ Targeted | StaticAbilities$ Quiet | SubAbility$ Rest\n\
    SVar:Quiet:Mode$ CantBeCast | Caster$ Player.IsRemembered | ValidCard$ Card\n\
    SVar:Rest:DB$ Effect | Name$ No rush | Condition$ Kicked | StaticAbilities$ NoRush\n\
    SVar:NoRush:Mode$ CantAttack | ValidCard$ Creature\nOracle:That player can't cast any spells this turn.";
const COUNTER: &str = "Name:Test Last Word\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SubAbility$ End\n\
    SVar:End:DB$ Effect | RememberObjects$ TargetedController | StaticAbilities$ Quiet\n\
    SVar:Quiet:Mode$ CantBeCast | Caster$ Player.IsRemembered | ValidCard$ Card\nOracle:Text.";
const STUDY: &str = "Name:Test Shut Library\nManaCost:0\nTypes:Instant\n\
    A:SP$ Effect | ValidTgts$ Player | RememberObjects$ Targeted | StaticAbilities$ Quiet,Stop | SubAbility$ Study\n\
    SVar:Quiet:Mode$ CantBeCast | Caster$ Player.IsRemembered | ValidCard$ Instant,Sorcery\n\
    SVar:Stop:Mode$ CantBeActivated | Activator$ Player.IsRemembered | ValidSA$ Activated.!ManaAbility | ValidCard$ Card\n\
    SVar:Study:DB$ Draw\nOracle:Text.";
const HAWK: &str = "Name:Test Dawn Hawk\nManaCost:U\nTypes:Creature Bird\nPT:1/3\n\
    T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Strike\n\
    SVar:Strike:DB$ Effect | StaticAbilities$ Quiet | RememberObjects$ TriggeredDefendingPlayer\n\
    SVar:Quiet:Mode$ CantBeCast | Caster$ Player.IsRemembered | ValidCard$ Card\nOracle:Text.";

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(cards, &[]),
        869,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
        sc.card(p, Hand, "Test Whisper");
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn offered(s: &Script, name: &str) -> bool {
    s.has(|s, o| matches!(o,OptionDesc::CastSpell{card} if s.name(*card)==name))
}

#[test]
fn text_names_the_player_and_rejects_incomplete_rules() {
    for (src, expected) in [
        (HUSH, "target player can't cast spells"),
        (COUNTER, "its controller can't cast spells"),
        (
            STUDY,
            "that player can't activate abilities that aren't mana abilities",
        ),
        (HAWK, "defending player can't cast spells"),
    ] {
        let cat = forge_test_catalog(&[src], &[]);
        let name = src.lines().next().unwrap().strip_prefix("Name:").unwrap();
        let text = card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" ");
        assert!(text.to_ascii_lowercase().contains(expected), "{text}");
        assert!(
            text.to_ascii_lowercase().contains("until end of turn") || text.contains("this turn"),
            "{text}"
        );
    }
    for invalid in [
        HUSH.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        HUSH.replace("Targeted |", "Targeted | Duration$ Permanent |"),
        HUSH.replace("ValidCard$ Card", "ValidCard$ Card | Origin$ Exile"),
        STUDY.replace("Activated.!ManaAbility", "Activated"),
        STUDY.replace("Quiet,Stop", "Quiet,Stop,Quiet"),
        COUNTER.replace("TargetedController", "TargetedOwner"),
        HAWK.replace("TriggeredDefendingPlayer", "TriggeredAttackingPlayer"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}

#[test]
fn one_banned_player_and_only_kicking_stops_all_declarations() {
    for paid in [false, true] {
        let mut sc = scenario(&[HUSH, LYNX, WHISPER]);
        sc.card(A, Hand, "Test Hush");
        sc.cards(A, Battlefield, &["Test Lynx", "Island"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Hush")
            .pick("kicker", |_, o| {
                if paid {
                    matches!(o, OptionDesc::PayCost { .. })
                } else {
                    *o == OptionDesc::Decline
                }
            })
            .target_player(B)
            .pay()
            .pass_all();
        assert!(offered(&s, "Test Whisper"));
        s.pass();
        assert_eq!(s.who(), B);
        assert!(!offered(&s, "Test Whisper"));
        s.pass();
        assert!(offered(&s, "Test Whisper"));
        s.pass().pass_all();
        assert_eq!(s.has(|_, o| matches!(o, OptionDesc::Attack { .. })), !paid);
        if paid {
            for _ in 0..15 {
                if s.st.turn.active == B && s.who() == B {
                    break;
                }
                s.pass_all();
            }
            assert_eq!(s.st.turn.active, B);
            assert!(offered(&s, "Test Whisper"));
        }
    }
}

#[test]
fn controller_lki_and_uncounterable_spells() {
    for protected in [false, true] {
        let first = if protected {
            LYNX.replace("Oracle:", "R:Event$ Counter | Layer$ CantHappen | ValidCard$ Card.Self | ValidSA$ Spell\nOracle:")
        } else {
            LYNX.into()
        };
        let mut sc = scenario(&[&first, COUNTER, WHISPER]);
        sc.card(A, Hand, "Test Lynx");
        sc.card(B, Hand, "Test Last Word");
        let mut s = Script::new(sc.build());
        s.cast("Test Lynx")
            .pass()
            .cast("Test Last Word")
            .target("Test Lynx")
            .pass_all();
        assert_eq!(s.st.stack.len(), usize::from(protected));
        assert_eq!(s.who(), A);
        assert!(!offered(&s, "Test Whisper"));
        s.pass();
        assert!(offered(&s, "Test Whisper"));
    }
}

#[test]
fn restrictions_filter_proposed_spells_and_leave_mana_abilities_available() {
    const WELL: &str = "Name:Test Well\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T | Produced$ C\nA:AB$ Draw | Cost$ T\nOracle:Text.";
    for creatures in [false, true] {
        let effect = if creatures {
            STUDY
                .lines()
                .filter(|line| !line.starts_with("SVar:Stop:"))
                .collect::<Vec<_>>()
                .join("\n")
                .replace("Quiet,Stop", "Quiet")
                .replace("Instant,Sorcery", "Creature")
        } else {
            STUDY.into()
        };
        let mut sc = scenario(&[&effect, WELL, WHISPER, LYNX]);
        sc.cards(A, Hand, &["Test Lynx", "Test Shut Library", "Forest"]);
        sc.card(A, Battlefield, "Test Well");
        let mut s = Script::new(sc.build());
        s.cast("Test Shut Library").target_player(A).pass_all();
        assert_eq!(offered(&s, "Test Whisper"), creatures);
        assert_eq!(offered(&s, "Test Lynx"), !creatures);
        assert!(s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
        assert!(s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })),
            creatures
        );
        assert_eq!(s.st.zones.list(Hand, A).len(), 4);
    }
}

#[test]
fn attack_trigger_identifies_only_that_defending_player() {
    let mut sc = scenario(&[HAWK, WHISPER]);
    sc.card(A, Battlefield, "Test Dawn Hawk");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick("attack third seat", |_, o| {
        matches!(o, OptionDesc::Attack { defender: C, .. })
    })
    .pass_all();
    for p in [A, B, C] {
        assert_eq!(s.who(), p);
        assert_eq!(offered(&s, "Test Whisper"), p != C);
        s.pass();
    }
}

#[test]
fn already_illegal_counter_target_skips_the_personal_restriction() {
    const OTHER: &str = "Name:Test Veto\nManaCost:0\nTypes:Instant\n\
        A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Text.";
    let mut sc = scenario(&[LYNX, WHISPER, COUNTER, OTHER]);
    sc.card(A, Hand, "Test Lynx");
    sc.card(B, Hand, "Test Last Word");
    sc.card(C, Hand, "Test Veto");
    let mut s = Script::new(sc.build());
    s.cast("Test Lynx")
        .pass()
        .cast("Test Last Word")
        .target("Test Lynx")
        .pass()
        .cast("Test Veto")
        .target("Test Lynx")
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.who(), A);
    assert!(offered(&s, "Test Whisper"));
}
