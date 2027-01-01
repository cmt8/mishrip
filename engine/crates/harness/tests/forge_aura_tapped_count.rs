//! D-1647. See docs/rules-notes/d1647-aura-tapped-count.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FROST: &str = "Name:Test Ice Bind\nManaCost:0\nTypes:Enchantment Aura\nK:Flash\nK:Enchant:Creature.OppCtrl:creature an opponent controls\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Stop | TriggerDescription$ Text.\n\
SVar:Stop:DB$ RemoveFromCombat | Defined$ Enchanted | SubAbility$ See\n\
SVar:See:DB$ Draw | NumCards$ N\n\
SVar:N:Count$Valid Creature.tapped+ControlledBy Player.EnchantedController\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\n\
S:Mode$ CantAttack,CantBlock | ValidCard$ Creature.EnchantedBy | Secondary$ True | Description$ Text.\n\
Oracle:Flash\\nEnchant creature an opponent controls\\nWhen this Aura enters, remove enchanted creature from combat. Then draw a card for each tapped creature its controller controls.\\nEnchanted creature loses all abilities and can't attack or block.";
const SPELL: &str = "Test Ice Bind";
const RAIDER: &str =
    "Name:Test Snow Hawk\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Flying\nOracle:Flying";
const KILL: &str = "Name:Test Summer Heat\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAP: &str = "Name:Test Deep Cold\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn game(active: PlayerId) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                FROST,
                RAIDER,
                KILL,
                TAP,
                "Name:Test Ground Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:Text.",
            ],
            &[],
        ),
        1647,
    );
    sc.turn(active, Step::BeginningOfCombat);
    sc.cards(A, Hand, &[SPELL, "Test Deep Cold", "Test Summer Heat"]);
    for player in [A, B, C] {
        sc.library(player, "Plains", 8);
        let tapped = sc.card(player, Battlefield, "Test Snow Hawk");
        sc.tapped(tapped);
    }
    let land = sc.card(B, Battlefield, "Forest");
    sc.tapped(land);
    let host = sc.card(B, Battlefield, "Test Snow Hawk");
    let other = sc.card(B, Battlefield, "Test Snow Hawk");
    sc.card(A, Battlefield, "Test Ground Fox");
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("remove enchanted creature from combat")
            && text.contains("each tapped creature its controller controls"),
        "{text}"
    );
    (s, host, other)
}
fn draws(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Drew { player: A, .. }))
}

#[test]
fn removal_waits_for_resolution_and_counts_the_still_tapped_attacker() {
    for break_aura in [false, true] {
        let (mut s, attacker, other) = game(B);
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: A,
            }
        });
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(engine_core::Response::Pick(Vec::new()));
        }
        s.pass().pass();
        assert_eq!(s.who(), A);
        s.cast(SPELL).target_object(attacker).pass_all();
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
        assert!(!chars(&s.st, attacker).keywords.contains(&Keyword::Flying));
        s.pass()
            .pass()
            .cast("Test Deep Cold")
            .target_object(other)
            .pass_all();
        if break_aura {
            s.pass()
                .pass()
                .cast("Test Summer Heat")
                .target(SPELL)
                .pass_all();
            assert!(chars(&s.st, attacker).keywords.contains(&Keyword::Flying));
        }
        let mut other_game = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut other_game] {
            g.pass_all();
            assert!(g.st.combat.as_ref().unwrap().attackers.is_empty());
            assert!(g.st.object(attacker).tapped);
            assert_eq!(draws(g), 3);
        }
        assert_eq!(s.st.state_hash(), other_game.st.state_hash());
    }
}

#[test]
fn a_departed_creature_leaves_no_attachment_for_the_count() {
    let (mut s, host, _) = game(A);
    s.cast(SPELL).target_object(host).pass_all();
    s.cast("Test Summer Heat")
        .target_object(host)
        .pass_all()
        .pass_all();
    assert_eq!(draws(&s), 0);
    assert!(s.find(A, Graveyard, SPELL).is_some());
}

#[test]
fn a_control_restriction_does_not_weaken_the_attack_or_block_prohibition() {
    for active in [B, A] {
        let (mut s, host, other) = game(active);
        if active == B {
            s.pass().pass();
        }
        s.cast(SPELL).target_object(host).pass_all().pass_all();
        assert_eq!(draws(&s), 1);
        s.pass_all();
        if active == B {
            assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
            for id in [host, other] {
                assert_eq!(
                    s.options().contains(&OptionDesc::Attack {
                        attacker: id,
                        defender: A
                    }),
                    id == other
                );
            }
        } else {
            s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            })
            .pass_all();
            assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
            for id in [host, other] {
                assert_eq!(
                    s.options()
                        .iter()
                        .any(|o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==id)),
                    id == other
                );
            }
        }
    }
}

#[test]
fn reject_substituted_host_player_or_count() {
    for bad in [
        FROST.replace("Player.EnchantedController", "Player.EnchantedOwner"),
        FROST.replace("Creature.tapped", "Creature.tapped+Other"),
        FROST.replace("Enchant:Creature.OppCtrl", "Enchant:Permanent"),
        FROST.replace("Card.Self", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
