//! D-140. Invented scripts, games and guard checks. See
//! docs/rules-notes/d140-attachment-counts.md.

use card_model::describe::rules_text;
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:1\nTypes:{types}\n{body}\nOracle:Text.")
}

fn aura(body: &str) -> String {
    card(
        "Test Silk",
        "Enchantment Aura",
        &format!("K:Enchant:Creature\n{body}"),
    )
}

fn gear(body: &str) -> String {
    card(
        "Test Shield",
        "Artifact Equipment",
        &format!("K:Equip:1\n{body}"),
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        140,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 5]);
    sc
}

fn cut() -> String {
    card(
        "Test Cut",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    )
}

// CR 301.5, 303.4, 613.4. Whose attachments they are doesn't matter.
// The host's own static count follows a move.
#[test]
fn count_both_kinds_and_move_the_equipment() {
    let c = card(
        "Test Collector",
        "Creature Human",
        "PT:2/2\nS:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | AddToughness$ Y | Description$ Text.\n\
         SVar:X:Count$Valid Equipment.Attached,Aura.Attached\n\
         SVar:Y:Count$Valid Aura.Attached",
    );
    let mut sc = scenario(&[&c, &aura(""), &gear("")]);
    let a = sc.card(P0, Zone::Battlefield, "Test Collector");
    let b = sc.card(P0, Zone::Battlefield, "Test Collector");
    let e = sc.card(P0, Zone::Battlefield, "Test Shield");
    let silk = sc.card(P1, Zone::Battlefield, "Test Silk");
    sc.attach(e, a);
    sc.attach(silk, a);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, a).power, Some(4));
    assert_eq!(chars(&s.st, a).toughness, Some(3));
    assert_eq!(chars(&s.st, b).power, Some(2));
    s.activate("Test Shield").target_object(b).pay().pass_all();
    assert_eq!(chars(&s.st, a).power, Some(3));
    assert_eq!(chars(&s.st, b).power, Some(3));
    assert_eq!(chars(&s.st, b).toughness, Some(2));
}

// CR 608.2h. Count the actual attachments when the instruction is reached.
// If the source left, even an Aura that also died still counts.
#[test]
fn a_gone_source_remembers_both_counts_through_save_and_load() {
    for filter in [
        "Aura.Attached",
        "Equipment.Attached",
        "Aura.Attached,Equipment.Attached",
    ] {
        let c = card(
            "Test Collector",
            "Creature Human",
            &format!(
                "PT:2/2\nA:AB$ GainLife | Cost$ 1 | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid {filter}"
            ),
        );
        let mut sc = scenario(&[
            &c,
            &aura("A:AB$ Attach | Cost$ 1 | ValidTgts$ Creature | SpellDescription$ Text."),
            &gear(""),
            &cut(),
        ]);
        let source = sc.card(P0, Zone::Battlefield, "Test Collector");
        let other = sc.card(P1, Zone::Battlefield, "Test Golem");
        let e = sc.card(P1, Zone::Battlefield, "Test Shield");
        let silk = sc.card(P0, Zone::Battlefield, "Test Silk");
        sc.attach(e, source);
        sc.attach(silk, other);
        sc.card(P0, Zone::Hand, "Test Cut");
        let mut s = Script::new(sc.build());
        let before = s.st.player(P0).life;
        s.activate("Test Collector").pay();
        s.activate("Test Silk")
            .target_object(source)
            .pay()
            .pass_all();
        s.cast("Test Cut").target_object(source).pay().pass_all();
        assert!(s.find(P0, Zone::Graveyard, "Test Silk").is_some());
        assert_eq!(s.st.object(e).attached_to, None);
        let hash = s.st.state_hash();
        s.st = load_json(&save_json(&s.st)).unwrap();
        assert_eq!(s.st.state_hash(), hash);
        s.pass_all();
        assert_eq!(
            s.st.player(P0).life,
            before + if filter.contains(',') { 2 } else { 1 }
        );
    }
}

// CR 613.4, 603.10a. Both attachments and the creature may leave together.
// The old relationship and the old subtype determine the trigger.
#[test]
fn a_qualified_host_dies_with_the_equipment() {
    let e = gear(
        "T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.AttachedBy+Human | Execute$ Gain | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ 2",
    );
    let human = card("Test Scout", "Creature Human", "PT:2/2");
    let all = card(
        "Test Sweep",
        "Sorcery",
        "A:SP$ DestroyAll | ValidCards$ Creature,Artifact | SpellDescription$ Text.",
    );
    for is_human in [false, true] {
        let mut sc = scenario(&[&e, &human, &all]);
        let h = sc.card(P0, Zone::Battlefield, "Test Scout");
        let g = sc.card(P1, Zone::Battlefield, "Test Golem");
        let shield = sc.card(P0, Zone::Battlefield, "Test Shield");
        sc.attach(shield, if is_human { h } else { g });
        sc.card(P0, Zone::Hand, "Test Sweep");
        let mut s = Script::new(sc.build());
        let before = s.st.player(P0).life;
        s.cast("Test Sweep").pay().pass_all().keep_graveyard_order();
        assert_eq!(s.st.stack.len(), usize::from(is_human));
        if is_human {
            s.pass_all();
            assert_eq!(s.st.player(P0).life, before + 2);
        }
    }
}

// CR 601.2h. Only the enchanted permanent is eligible, and the player
// paying must control it.
#[test]
fn sacrifice_only_the_own_host() {
    let a = aura(
        "A:AB$ GainLife | Cost$ Sac<1/Card.AttachedBy/enchanted creature> | LifeAmount$ 3 | SpellDescription$ Text.",
    );
    for player in [P0, P1] {
        let mut sc = scenario(&[&a]);
        let host = sc.card(player, Zone::Battlefield, "Test Golem");
        let other = sc.card(P0, Zone::Battlefield, "Test Golem");
        let silk = sc.card(P0, Zone::Battlefield, "Test Silk");
        sc.attach(silk, host);
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==silk)),
            player == P0
        );
        if player == P0 {
            s.activate("Test Silk");
            if s.kind() == ChoiceKind::Sacrifice {
                assert!(!s.has(|_, o| *o == OptionDesc::Card { card: other }));
                s.pick("host", |_, o| *o == OptionDesc::Card { card: host });
            }
            assert!(!s.st.objects.contains_key(&host));
            assert!(s.st.objects.contains_key(&other));
        }
    }
}

// CR 601.2c, 608.2b. Test the host's controller when the target is
// chosen, and again on resolution after the Aura moved.
#[test]
fn an_aura_target_depends_on_its_host() {
    let a = aura("A:AB$ Attach | Cost$ 1 | ValidTgts$ Creature | SpellDescription$ Text.");
    let cut = card(
        "Test Tear",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Aura.AttachedTo Creature.YouCtrl | SpellDescription$ Text.",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:Destroy target Aura attached to a creature you control.",
    );
    let mut sc = scenario(&[&a, &cut]);
    let mine = sc.card(P0, Zone::Battlefield, "Test Golem");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Golem");
    let silk = sc.card(P0, Zone::Battlefield, "Test Silk");
    let rival = sc.card(P1, Zone::Battlefield, "Test Silk");
    let other = sc.card(P0, Zone::Battlefield, "Test Silk");
    sc.attach(silk, mine);
    sc.attach(rival, mine);
    sc.attach(other, theirs);
    sc.card(P0, Zone::Hand, "Test Tear");
    let mut s = Script::new(sc.build());
    s.cast("Test Tear");
    assert!(s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(rival)
        }));
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(other)
        }));
    s.target_object(silk).pay();
    s.pick(
        "move it",
        |_, o| matches!(o, OptionDesc::ActivateAbility{source,..} if *source==silk),
    )
    .target_object(theirs)
    .pay()
    .pass_all()
    .pass_all();
    assert_eq!(s.st.object(silk).attached_to, Some(theirs));
}

// CR 601.2a, 707.10. The copy of the flashback spell was never cast.
#[test]
fn the_zone_the_spell_was_cast_from() {
    let gain = card(
        "Test Echo",
        "Instant",
        "A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
         K:Flashback:1\nSVar:X:Count$wasCastFromGraveyard.4.1",
    );
    let copy = card(
        "Test Repeat",
        "Instant",
        "A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&gain, &copy]);
    let spell = sc.card(P0, Zone::Hand, "Test Echo");
    sc.card(P0, Zone::Hand, "Test Repeat");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(spell))
            .join(" ")
            .contains("cast from a graveyard")
    );
    let before = s.st.player(P0).life;
    s.cast("Test Echo").pay().pass_all();
    assert_eq!(s.st.player(P0).life, before + 1);
    s.cast_with("Test Echo").pay();
    s.cast("Test Repeat")
        .target("Test Echo")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P0).life, before + 2);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, before + 6);
}

#[test]
fn unsupported_attachment_and_cast_forms_stay_blocked() {
    for filter in [
        "Card.Attached",
        "Equipment.Attached+YouCtrl",
        "Aura.Attached,Equipment.Attached+Other",
        "Aura.AttachedTo You",
        "Aura.AttachedTo Creature.Other",
        "Creature.AttachedByTargeted",
        "Aura.Attached+AttachedTo Creature",
    ] {
        let c = card(
            "Test Invalid",
            "Creature Human",
            &format!(
                "PT:2/2\nA:AB$ GainLife | Cost$ 1 | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid {filter}"
            ),
        );
        assert!(!forge_test_blockers(&c).is_empty(), "{filter}");
    }
    for rhs in [
        "YourGraveyard.3.1",
        "Graveyard.3.X",
        "Library.2.1.0",
        "ExileByYou.3.1",
        "Graveyard.X.2",
    ] {
        let c = card(
            "Test Invalid",
            "Instant",
            &format!(
                "A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$wasCastFrom{rhs}"
            ),
        );
        assert!(!forge_test_blockers(&c).is_empty(), "{rhs}");
    }
    let c = gear(
        "A:AB$ GainLife | Cost$ 1 | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$wasCastFromGraveyard.4.1",
    );
    assert!(!forge_test_blockers(&c).is_empty());
}

// CR 603.4, 608.2h. Even if the source Aura leaves in response,
// recheck the state of the permanent it was last attached to.
#[test]
fn check_the_condition_on_the_last_host_twice() {
    let a = aura(
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | IsPresent$ Creature.AttachedBy+untapped | PresentCompare$ EQ1 | Execute$ Life | TriggerDescription$ Text.\n\
        SVar:Life:DB$ GainLife | LifeAmount$ 3",
    );
    let tap = card(
        "Test Sleep",
        "Instant",
        "A:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let rip = card(
        "Test Rip",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.",
    );
    for (tapped, in_response) in [(true, false), (false, true), (false, false)] {
        let mut sc = scenario(&[&a, &tap, &rip]);
        let host = sc.card(P1, Zone::Battlefield, "Test Golem");
        if tapped {
            sc.tapped(host);
        }
        sc.cards(P0, Zone::Hand, &["Test Silk", "Test Sleep", "Test Rip"]);
        let mut s = Script::new(sc.build());
        let before = s.st.player(P0).life;
        s.cast("Test Silk").target_object(host).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!tapped));
        if !tapped {
            s.cast("Test Rip").target("Test Silk").pay().pass_all();
            if in_response {
                s.cast("Test Sleep").target_object(host).pay().pass_all();
            }
            s.pass_all();
            assert_eq!(
                s.st.player(P0).life,
                before + if in_response { 0 } else { 3 }
            );
        }
    }
}

// CR 613.4. Count other hosts as well. The controller restriction before
// "+AttachedTo" belongs to the Aura itself.
#[test]
fn count_the_auras_on_any_creature_in_the_layer_view() {
    let a = aura(
        "S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ X | Description$ Text.\n\
        SVar:X:Count$Valid Aura.YouCtrl+AttachedTo Creature",
    );
    let mut sc = scenario(&[&a]);
    let mine = sc.card(P0, Zone::Battlefield, "Test Golem");
    let other = sc.card(P1, Zone::Battlefield, "Test Golem");
    for (p, host) in [(P0, mine), (P0, other), (P1, other)] {
        let silk = sc.card(p, Zone::Battlefield, "Test Silk");
        sc.attach(silk, host);
    }
    let s = Script::new(sc.build());
    assert_eq!(chars(&s.st, mine).power, Some(4));
    assert_eq!(chars(&s.st, other).power, Some(5));
}

// CR 608.2h. The spell's graveyard branch can itself count objects at
// resolution. The other player's graveyard isn't included.
#[test]
fn count_the_graveyard_when_the_cast_spell_resolves() {
    let echo = card(
        "Test Echo",
        "Instant",
        "A:SP$ GainLife | LifeAmount$ Y | SpellDescription$ Text.\n\
        K:Flashback:1\nSVar:Y:Count$wasCastFromGraveyard.X.2\nSVar:X:Count$ValidGraveyard Creature.YouCtrl",
    );
    let mut sc = scenario(&[&echo, &cut()]);
    sc.cards(
        P0,
        Zone::Graveyard,
        &["Test Echo", "Test Golem", "Test Golem"],
    );
    sc.card(P1, Zone::Graveyard, "Test Golem");
    sc.card(P0, Zone::Hand, "Test Cut");
    let host = sc.card(P0, Zone::Battlefield, "Test Golem");
    let mut s = Script::new(sc.build());
    let before = s.st.player(P0).life;
    s.cast_with("Test Echo").pay();
    s.cast("Test Cut")
        .target_object(host)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P0).life, before + 3);
}

// CR 608.2b–c, 701.8a. Destroy just the attachments, or the hosts
// and attachments together. An unattached Equipment is never hit.
#[test]
fn destroying_attached_objects_and_their_hosts() {
    for targeted in [false, true] {
        let filter = if targeted {
            "Aura.AttachedTo Targeted,Equipment.AttachedTo Targeted | ValidTgts$ Creature"
        } else {
            "Creature,Permanent.AttachedTo Creature"
        };
        let sweep = card(
            "Test Sweep",
            "Sorcery",
            &format!("A:SP$ DestroyAll | ValidCards$ {filter} | SpellDescription$ Text."),
        );
        let mut sc = scenario(&[&aura(""), &gear(""), &sweep]);
        let mine = sc.card(P0, Zone::Battlefield, "Test Golem");
        let other = sc.card(P1, Zone::Battlefield, "Test Golem");
        let silk = sc.card(P1, Zone::Battlefield, "Test Silk");
        let e = sc.card(P1, Zone::Battlefield, "Test Shield");
        let a = sc.card(P0, Zone::Battlefield, "Test Shield");
        let free = sc.card(P0, Zone::Battlefield, "Test Shield");
        sc.attach(silk, other);
        sc.attach(e, other);
        sc.attach(a, mine);
        sc.card(P0, Zone::Hand, "Test Sweep");
        let mut s = Script::new(sc.build());
        s.cast("Test Sweep");
        if targeted {
            s.target_object(other);
        }
        s.pay().pass_all();
        assert!(!s.st.objects.contains_key(&silk));
        assert!(!s.st.objects.contains_key(&e));
        for id in [mine, other, a] {
            assert_eq!(s.st.objects.contains_key(&id), targeted);
        }
        assert!(s.st.objects.contains_key(&free));
    }
    for shape in [
        "Aura.AttachedTo Targeted",
        "Aura.AttachedTo Targeted | ValidTgts$ Player",
        "Aura.AttachedTo Targeted,Creature | ValidTgts$ Land",
        "Aura.AttachedTo Targeted | ValidTgts$ Creature | TargetMax$ 2",
        "Aura.AttachedTo You",
        "Aura.AttachedTo Creature | ValidTgts$ Creature",
    ] {
        let c = card(
            "Test Sweep",
            "Sorcery",
            &format!("A:SP$ DestroyAll | ValidCards$ {shape} | SpellDescription$ Text."),
        );
        assert!(!forge_test_blockers(&c).is_empty(), "{shape}");
    }
}

// D-120 + D-140. Use the layer walk's current view for both directions
// of the relationship. The host's subtype changes the Equipment's bonus.
#[test]
fn count_auras_and_check_the_current_hosts_subtype() {
    let host = card(
        "Test Channeler",
        "Creature Warrior",
        "PT:1/2\nS:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | AddToughness$ X | Description$ Text.\n\
        SVar:X:Count$Valid Aura.Attached/Times.2",
    );
    let shield = gear(
        "S:Mode$ Continuous | AffectedDefined$ Equipped | AddPower$ X | AddToughness$ 1 | Description$ Text.\n\
        SVar:X:Count$Compare Y GE1.3.1\nSVar:Y:Count$Valid Warrior.AttachedBy",
    );
    let other = card("Test Reader", "Creature Wizard", "PT:1/2");
    let mut sc = scenario(&[&host, &shield, &other, &aura("")]);
    let a = sc.card(P0, Zone::Battlefield, "Test Channeler");
    let b = sc.card(P0, Zone::Battlefield, "Test Reader");
    for p in [P0, P1] {
        let silk = sc.card(p, Zone::Battlefield, "Test Silk");
        sc.attach(silk, a);
    }
    let e = sc.card(P0, Zone::Battlefield, "Test Shield");
    sc.attach(e, a);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, a).power, Some(8));
    assert_eq!(chars(&s.st, a).toughness, Some(7));
    s.activate("Test Shield").target_object(b).pay().pass_all();
    assert_eq!(chars(&s.st, a).power, Some(5));
    assert_eq!(chars(&s.st, a).toughness, Some(6));
    assert_eq!(chars(&s.st, b).power, Some(2));
    assert_eq!(chars(&s.st, b).toughness, Some(3));
}
