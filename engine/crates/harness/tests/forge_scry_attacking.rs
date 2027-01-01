//! After scrying, a player can reveal the card and put a creature onto the battlefield
//! attacking. Check its subtype after entry.

use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BANNER: &str = "Name:Test Lantern Banner\nManaCost:2\nTypes:Artifact\n\
T:Mode$ AttackersDeclared | AttackingPlayer$ You | TriggerZones$ Battlefield | Execute$ Sort | TriggerDescription$ Text.\n\
SVar:Sort:DB$ Scry | ScryNum$ 2 | SubAbility$ Show\n\
SVar:Show:DB$ Dig | ChangeNum$ All | RevealOptional$ True | DigNum$ 1 | RememberRevealed$ True | ChangeValid$ Creature.IsRemembered | DestinationZone$ Battlefield | Tapped$ True | Attacking$ True | SubAbility$ Wings\n\
SVar:Wings:DB$ Pump | Defined$ Remembered | KW$ Flying | Duration$ UntilYourNextTurn | ConditionPresent$ Scout.YouCtrl | SubAbility$ Cover\n\
SVar:Cover:DB$ Pump | Defined$ Remembered | KW$ Hexproof | Duration$ UntilYourNextTurn | ConditionPresent$ Elf.YouCtrl | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Whenever you attack, scry 2, then you may reveal the top card of your library. Put a revealed creature card onto the battlefield tapped and attacking. It gains flying if you control a Scout and hexproof if you control an Elf until your next turn.";
const SCOUT: &str = "Name:Test Beacon Scout\nManaCost:2\nTypes:Creature Scout\nPT:1/2\nOracle:";
const GUARD: &str = "Name:Test Lantern Guard\nManaCost:2\nTypes:Creature Human\nPT:2/3\nOracle:";
const GUEST: &str = "Name:Test Lantern Rider\nManaCost:4\nTypes:Creature Elf\nPT:3/4\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Act | TriggerDescription$ Text.\n\
SVar:Act:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const BAN: &str = "Name:Test White Screen\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen\nOracle:Text.";

fn reveal(scout: bool, card: &str, ban: bool) -> Script {
    assert_eq!(forge_test_blockers(BANNER), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BANNER, SCOUT, GUEST, GUARD, BAN], &[]),
        1845,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, "Test Lantern Banner");
    let attacker = sc.card(
        A,
        Battlefield,
        if scout {
            "Test Beacon Scout"
        } else {
            "Test Lantern Guard"
        },
    );
    if !scout {
        sc.card(C, Battlefield, "Test Beacon Scout");
    }
    if ban {
        sc.card(B, Battlefield, "Test White Screen");
    }
    let top = sc.card(A, Library, card);
    let unwanted = sc.card(A, Library, "Island");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("scry 2")
            && text.contains("tapped and attacking")
            && text.contains("flying if you control a Scout")
            && text.contains("hexproof if you control an Elf"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    for _ in 0..2 {
        if s.kind() == ChoiceKind::Priority {
            s.pass_all();
        }
    }
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("bottom the island", |_, o| {
        *o == OptionDesc::Card { card: unwanted }
    });
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.st.zones.list(Library, A).last(), Some(&top));
    assert!(player_view(&s.st, B).revealed.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    s
}

#[test]
fn cr_508_4_public_reveal_then_a_new_defender_and_checks_after_entry() {
    for scout in [true, false] {
        let mut s = reveal(scout, "Test Lantern Rider", false);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("show", |_, o| *o == OptionDesc::Accept);
            assert_eq!(
                g.count(|e| matches!(e, Event::Revealed { player: A, .. })),
                1
            );
            let ChoiceKind::ChooseDefender { attacker } = g.kind() else {
                panic!("{:?}", g.kind())
            };
            assert!(g.st.object(attacker).tapped);
            g.pick("attack elsewhere", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: C,
                }
            });
            assert_eq!(chars(&g.st, attacker).has(Keyword::Flying), scout);
            assert!(chars(&g.st, attacker).has(Keyword::Hexproof));
            assert!(player_view(&g.st, B).revealed.is_empty());
            assert!(g.st.stack.is_empty());
            for next in [B, A] {
                for _ in 0..50 {
                    if g.st.turn.active == next {
                        break;
                    }
                    match g.kind() {
                        ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                            g.respond(Response::Pick(Vec::new()));
                        }
                        _ => {
                            g.pass_all();
                        }
                    }
                }
                assert_eq!(g.st.turn.active, next);
                assert_eq!(chars(&g.st, attacker).has(Keyword::Hexproof), next == B);
                assert_eq!(g.st.player(C).life, 37);
                assert_eq!(g.st.player(A).life, 40);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}

#[test]
fn decline_noncreature_or_prevented_entry_leave_top_card_in_place() {
    for (accept, card, ban) in [
        (false, "Test Lantern Rider", false),
        (true, "Forest", false),
        (true, "Test Lantern Rider", true),
    ] {
        let mut s = reveal(true, card, ban);
        let top = *s.st.zones.list(Library, A).last().unwrap();
        s.pick("reveal decision", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(accept)
        );
        assert_eq!(s.st.zones.list(Library, A).last(), Some(&top));
        assert!(s.st.stack.is_empty());
        assert!(player_view(&s.st, B).revealed.is_empty());
        assert!(s.find(A, Battlefield, "Test Lantern Rider").is_none());
        let scout = s.find(A, Battlefield, "Test Beacon Scout").unwrap();
        assert!(!chars(&s.st, scout).has(Keyword::Flying));
    }
}

#[test]
fn malformed_or_recursive_followups_stay_blocked() {
    for (other, instead) in [
        ("ChangeNum$ All", "ChangeNum$ 1"),
        ("DigNum$ 1", "DigNum$ 2"),
        ("Scout.YouCtrl", "Scout.OppCtrl"),
        ("UntilYourNextTurn", "EOT"),
        ("SubAbility$ End", "SubAbility$ Wings"),
        ("True | Attacking", "False | Attacking"),
    ] {
        assert!(
            !forge_test_blockers(&BANNER.replace(other, instead)).is_empty(),
            "{instead}"
        );
    }
}
