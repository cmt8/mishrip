//! D-343. Invented games in docs/rules-notes/d343-departure-cards.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Ferry Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/3\nOracle:";
const KILL: &str = "Name:Test Wreck\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Disperse\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PULL: &str = "Name:Test Upstream\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Capture\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Tide\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Rescue Rope\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard,Exile | ValidCard$ Card.AttachedBy | Execute$ ComeBack | TriggerDescription$ Text.\n\
 SVar:ComeBack:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Destination$ Battlefield | GainControl$ True\nOracle:Return that card to the battlefield under your control.";
const WATCH: &str = "Name:Test Ferryman\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard,Exile | TriggerZones$ Battlefield | ValidCard$ Creature.counters_GE1_P1P1 | Execute$ ComeBack | TriggerDescription$ Text.\n\
 SVar:ComeBack:DB$ ChangeZone | Origin$ Graveyard,Exile | Destination$ Battlefield | Defined$ TriggeredNewCardLKICopy | GainControl$ True\nOracle:Return that card to the battlefield under your control.";
const RETURN: &str = "Name:Test Ferry Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/3\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard,Exile | ValidCard$ Card.Self | Execute$ ComeBack | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:ComeBack:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Destination$ Library | LibraryPosition$ 2\nOracle:You may put it into its owner's library third from the top.";
const GRANT: &str = "Name:Test Safety Net\nManaCost:0\nTypes:Instant\n\
 A:SP$ Animate | ValidTgts$ Creature | Triggers$ Safety | SpellDescription$ Text.\n\
 SVar:Safety:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Reward | TriggerController$ TriggeredCardController | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True | Defined$ TriggeredNewCardLKICopy | SubAbility$ Gain\nSVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";

fn setup(fox: &str, n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[fox, KILL, EXILE, PULL, TAKE, SWEEP, AURA, WATCH, GRANT],
            &[],
        ),
        343,
    );
    sc.library(A, "Forest", 8);
    sc.library(B, "Forest", n);
    sc.cards(
        A,
        Hand,
        &[
            "Test Wreck",
            "Test Disperse",
            "Test Capture",
            "Test Upstream",
            "Test Safety Net",
            "Test Tide",
        ],
    );
    sc
}

#[test]
fn follow_the_enchanted_object_to_its_first_destination_only() {
    for action in ["Test Wreck", "Test Disperse", "Test Tide", "move again"] {
        let mut sc = setup(FOX, 6);
        let fox = sc.card(B, Battlefield, "Test Ferry Fox");
        let aura = sc.card(A, Battlefield, "Test Rescue Rope");
        sc.attach(aura, fox);
        let mut s = Script::new(sc.build());
        if action == "Test Tide" {
            s.cast(action).pay().pass_all();
        } else {
            s.cast(if action == "move again" {
                "Test Wreck"
            } else {
                action
            })
            .target_object(fox)
            .pay()
            .pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        let first = s.st.stack.last().unwrap().facts.moved.unwrap();
        assert_ne!(first, fox);
        if action == "move again" {
            s.cast("Test Upstream")
                .target_object(first)
                .pay()
                .pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let i = s.events.len();
        s.pass_all();
        saved.pass_all();
        assert_eq!(s.events[i..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        if action == "move again" {
            assert!(s.find(B, Battlefield, "Test Ferry Fox").is_none());
            assert_ne!(s.find(B, Exile, "Test Ferry Fox").unwrap(), first);
        } else {
            let now = s.find(B, Battlefield, "Test Ferry Fox").unwrap();
            assert_ne!(now, first);
            assert_eq!(chars(&s.st, now).controller, A);
        }
    }
}

#[test]
fn pre_departure_counters_are_checked_on_the_original_permanent() {
    for marked in [false, true] {
        let mut sc = setup(FOX, 6);
        let fox = sc.card(B, Battlefield, "Test Ferry Fox");
        sc.card(A, Battlefield, "Test Ferryman");
        if marked {
            sc.counters(fox, card_model::CounterKind::PlusOne, 1);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Disperse").target_object(fox).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(marked));
        if marked {
            s.pass_all();
            let now = s.find(B, Battlefield, "Test Ferry Fox").unwrap();
            assert_eq!(chars(&s.st, now).controller, A);
            assert_eq!(
                s.st.object(now)
                    .counters_of(card_model::CounterKind::PlusOne),
                0
            );
        }
    }
}

#[test]
fn the_last_controller_chooses_but_the_owner_gets_the_card() {
    for (n, accept, spell) in [
        (1, true, "Test Disperse"),
        (6, true, "Test Wreck"),
        (6, false, "Test Disperse"),
    ] {
        let mut sc = setup(RETURN, n);
        let fox = sc.card(B, Battlefield, "Test Ferry Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Capture").target_object(fox).pay().pass_all();
        s.cast(spell).target_object(fox).pay().pass_all().pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::MayAbility));
        s.pick("choose", |_, o| {
            if accept {
                *o == OptionDesc::Accept
            } else {
                *o == OptionDesc::Decline
            }
        });
        if accept {
            let pos = n.saturating_sub(2);
            assert_eq!(
                s.name(s.st.zones.libraries[B.index()][pos]),
                "Test Ferry Fox"
            );
        } else {
            assert!(s.find(B, Exile, "Test Ferry Fox").is_some());
        }
    }
}

#[test]
fn a_granted_death_trigger_belongs_to_the_creatures_last_controller() {
    let mut sc = setup(FOX, 6);
    let fox = sc.card(B, Battlefield, "Test Ferry Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Safety Net")
        .target_object(fox)
        .pay()
        .pass_all();
    s.cast("Test Wreck").target_object(fox).pay().pass_all();
    assert_eq!(s.st.stack.last().unwrap().controller, B);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 42);
    assert_eq!(s.st.player(A).life, 40);
    let now = s.find(B, Battlefield, "Test Ferry Fox").unwrap();
    assert!(s.st.object(now).tapped);
    assert_eq!(chars(&s.st, now).controller, B);
}

#[test]
fn reject_other_controllers_and_unrelated_or_narrower_origins() {
    for bad in [
        GRANT.replace("TriggeredCardController", "TriggeredCardOwner"),
        GRANT.replace("Card.Self", "Creature"),
        RETURN.replace("Graveyard,Exile", "Graveyard,Hand"),
        RETURN.replace("DB$ ChangeZone", "DB$ ChangeZone | Origin$ Graveyard"),
        WATCH.replace("Mode$ ChangesZone", "Mode$ ChangesZoneAll"),
        WATCH.replace("TriggeredNewCardLKICopy", "TriggeredCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1739. A direct host death trigger need not repeat the origin.
const MUTANT: &str =
    "Name:Test Ferry Mouse\nManaCost:3\nTypes:Creature Mouse\nPT:2/1\nK:Mutate:1\nOracle:Text.";
fn rescue() -> String {
    AURA.replace("Graveyard,Exile", "Graveyard").replace(
        "K:Enchant:Creature",
        "K:Enchant:Creature.YouCtrl:creature you control",
    )
}
fn rope() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&rescue(), FOX, MUTANT, SWEEP, KILL, EXILE, PULL], &[]),
        1739,
    );
    sc.turn(A, engine_core::turn::Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &["Test Wreck", "Test Tide", "Test Disperse", "Test Upstream"],
    );
    sc
}
#[test]
fn death_only_follows_the_borrowed_creature_when_the_attachment_also_leaves() {
    for exile in [false, true] {
        let mut sc = rope();
        let fox = sc.card(B, Battlefield, "Test Ferry Fox");
        sc.st.objects.get_mut(&fox).unwrap().controller = A;
        let aura = sc.card(A, Battlefield, "Test Rescue Rope");
        sc.attach(aura, fox);
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(aura)).join(" ");
        assert!(
            text.contains("dies") && text.contains("under your control"),
            "{text}"
        );
        if exile {
            s.cast("Test Disperse").target_object(fox).pay().pass_all();
            assert!(s.find(B, Exile, "Test Ferry Fox").is_some());
            assert!(s.st.stack.is_empty());
        } else {
            s.cast("Test Tide").pay().pass_all();
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            let now = s.find(B, Battlefield, "Test Ferry Fox").unwrap();
            assert_ne!(now, fox);
            assert_eq!(chars(&s.st, now).controller, A);
        }
        assert!(s.find(A, Graveyard, "Test Rescue Rope").is_some());
    }
}
#[test]
fn one_host_trigger_follows_all_remaining_physical_cards() {
    for take in [None, Some("Test Ferry Fox"), Some("Test Ferry Mouse")] {
        let mut sc = rope();
        let fox = sc.card(A, Battlefield, "Test Ferry Fox");
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, "Test Ferry Mouse");
        let aura = sc.card(A, Battlefield, "Test Rescue Rope");
        sc.attach(aura, fox);
        let mut s = Script::new(sc.build());
        s.cast_with("Test Ferry Mouse")
            .target_object(fox)
            .pay()
            .pass_all()
            .pick("below", |_, o| *o == OptionDesc::Mutate { above: false })
            .cast("Test Wreck")
            .target_object(fox)
            .pay()
            .pass_all();
        assert!(matches!(
            s.kind(),
            ChoiceKind::OrderMeld {
                zone: Graveyard,
                ..
            }
        ));
        s.respond(engine_core::Response::Order(vec![0, 1]));
        assert_eq!(s.st.stack.len(), 1);
        if let Some(name) = take {
            let card = s.find(A, Graveyard, name).unwrap();
            s.cast("Test Upstream").target_object(card).pay().pass_all();
        }
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pass_all();
            for name in ["Test Ferry Fox", "Test Ferry Mouse"] {
                assert!(
                    g.find(
                        A,
                        if Some(name) == take {
                            Exile
                        } else {
                            Battlefield
                        },
                        name
                    )
                    .is_some(),
                    "{name} {take:?}"
                );
            }
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn unsupported_origins_and_conditions_do_not_use_the_implicit_return() {
    for bad in [
        rescue().replace("Destination$ Graveyard","Destination$ Hand"),
        rescue().replace("GainControl$ True","GainControl$ True | Origin$ Battlefield"),
        rescue().replace("GainControl$ True","GainControl$ True | ConditionDefined$ TriggeredNewCardLKICopy | ConditionPresent$ Card.Fox"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");
    }
}
