//! D-129. "Enchanted creature", "equipped creature" in instructions. Invented
//! scripts compiled and played. Rules in docs/rules-notes/d129-host.md.

use card_model::describe::{ability_text, rules_text};
use engine_core::layers::chars;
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
        "Test Woven Seal",
        "Enchantment Aura",
        &format!("K:Enchant:Creature\n{body}"),
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        129,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    sc
}

fn blink(what: &str) -> String {
    card(
        "Test Quick Return",
        "Instant",
        &format!(
            "A:SP$ ChangeZone | ValidTgts$ {what} | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ DBReturn | SpellDescription$ Text.\n\
         SVar:DBReturn:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True"
        ),
    )
}

// CR 602.2a–b, 113.7a, 608.2h (2026-11-06). The ability is on the stack
// before costs are paid. Shroud doesn't prevent a nontargeted instruction.
#[test]
fn a_sacrificed_aura_remembers_its_host_even_after_save_and_load() {
    let seal = aura(
        "A:AB$ Pump | Cost$ Sac<1/CARDNAME> | Defined$ Enchanted | NumAtt$ 3 | SpellDescription$ Text.",
    );
    let unit = card("Test Hidden Bear", "Creature Bear", "PT:2/2\nK:Shroud");
    let mut sc = scenario(&[&seal, &unit]);
    let host = sc.card(P1, Zone::Battlefield, "Test Hidden Bear");
    let id = sc.card(P0, Zone::Battlefield, "Test Woven Seal");
    sc.attach(id, host);
    let mut s = Script::new(sc.build());
    s.activate("Test Woven Seal");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(P0, Zone::Graveyard, "Test Woven Seal").is_some());
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
    assert_eq!(
        s.st.stack
            .last()
            .unwrap()
            .source_lki
            .as_ref()
            .unwrap()
            .attached_to,
        Some(host)
    );
    s.pass_all();
    assert_eq!(chars(&s.st, host).power, Some(5));
}

// CR 303.4m, 608.2h (2026-11-06). A trigger reads the host as it resolves.
// Reattaching the Aura before removing it updates which host is last known.
#[test]
fn a_trigger_follows_a_move_and_uses_the_latest_host() {
    let seal = aura(
        "A:AB$ Attach | Cost$ 1 | ValidTgts$ Creature | SpellDescription$ Text.\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigTap | TriggerDescription$ Text.\n\
         SVar:TrigTap:DB$ Tap | Defined$ Enchanted",
    );
    let rip = card(
        "Test Tear",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.",
    );
    for remove in [false, true] {
        let mut sc = scenario(&[&seal, &rip]);
        let a = sc.card(P0, Zone::Battlefield, "Test Golem");
        let b = sc.card(P1, Zone::Battlefield, "Test Golem");
        sc.cards(P0, Zone::Hand, &["Test Woven Seal", "Test Tear"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Woven Seal").target_object(a).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.activate("Test Woven Seal")
            .target_object(b)
            .pay()
            .pass_all();
        if remove {
            s.cast("Test Tear")
                .target("Test Woven Seal")
                .pay()
                .pass_all();
        }
        assert!(!s.st.object(b).tapped);
        s.pass_all();
        assert!(!s.st.object(a).tapped);
        assert!(s.st.object(b).tapped);
    }
}

// CR 303.4f, 400.7 (2026-11-06). Returning an Aura through the attachment
// choice gives it a new identity. Its former activation still uses the old one.
#[test]
fn a_returned_aura_does_not_redirect_its_old_ability() {
    let seal = aura(
        "A:AB$ PutCounter | Cost$ 1 | Defined$ Enchanted | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&seal, &blink("Enchantment")]);
    let a = sc.card(P0, Zone::Battlefield, "Test Golem");
    let b = sc.card(P1, Zone::Battlefield, "Test Golem");
    let old = sc.card(P0, Zone::Battlefield, "Test Woven Seal");
    sc.attach(old, a);
    sc.card(P0, Zone::Hand, "Test Quick Return");
    let mut s = Script::new(sc.build());
    s.activate("Test Woven Seal").pay();
    s.cast("Test Quick Return")
        .target_object(old)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    s.pick("other host", |_, o| *o == OptionDesc::Card { card: b });
    let new = s.find(P0, Zone::Battlefield, "Test Woven Seal").unwrap();
    assert_ne!(old, new);
    assert_eq!(chars(&s.st, new).attached_to, Some(b));
    s.pass_all();
    assert_eq!(chars(&s.st, a).power, Some(3));
    assert_eq!(chars(&s.st, b).power, Some(2));
    s.activate("Test Woven Seal").pay().pass_all();
    assert_eq!(chars(&s.st, b).power, Some(3));
}

// CR 400.7, 608.2b (2026-11-06). A new object is never the old host.
// A missing host doesn't counter a nontargeted ability or stop its next instruction.
#[test]
fn the_host_that_left_is_not_the_returned_permanent() {
    let seal = aura(
        "A:AB$ ChangeZone | Cost$ 1 | Defined$ Enchanted | Origin$ Battlefield | Destination$ Exile | SubAbility$ DBLife | SpellDescription$ Text.\n\
         SVar:DBLife:DB$ GainLife | Defined$ You | LifeAmount$ 2",
    );
    for left in [false, true] {
        let mut sc = scenario(&[&seal, &blink("Creature")]);
        let host = sc.card(P0, Zone::Battlefield, "Test Golem");
        let id = sc.card(P0, Zone::Battlefield, "Test Woven Seal");
        sc.attach(id, host);
        sc.card(P0, Zone::Hand, "Test Quick Return");
        let mut s = Script::new(sc.build());
        s.activate("Test Woven Seal").pay();
        if left {
            s.cast("Test Quick Return")
                .target_object(host)
                .pay()
                .pass_all();
            assert!(!s.st.still_there(host));
        }
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 22);
        assert_eq!(s.find(P0, Zone::Battlefield, "Test Golem").is_some(), left);
        assert_eq!(s.find(P0, Zone::Exile, "Test Golem").is_some(), !left);
    }
}

// CR 301.5f, 702.26b, 702.26g (2026-11-06). An unattached Equipment has
// no host. An equipped creature phases out along with its Equipment.
#[test]
fn an_equipped_creature_can_phase_out() {
    let rig = card(
        "Test Mist Rig",
        "Artifact Equipment",
        "A:AB$ Phases | Cost$ 1 | Defined$ Equipped | SpellDescription$ Text.",
    );
    for attached in [false, true] {
        let mut sc = scenario(&[&rig]);
        let host = sc.card(P0, Zone::Battlefield, "Test Golem");
        let id = sc.card(P0, Zone::Battlefield, "Test Mist Rig");
        if attached {
            sc.attach(id, host);
        }
        let mut s = Script::new(sc.build());
        let def = s.st.card_def(id);
        assert_eq!(rules_text(def), ["{1}: Equipped creature phases out."]);
        assert_eq!(ability_text(def, &def.abilities[0]), rules_text(def)[0]);
        s.activate("Test Mist Rig").pay().pass_all();
        for object in [id, host] {
            assert_eq!(s.st.object(object).zone == Zone::PhasedOut, attached);
        }
    }
}

// CR 701.19a, 113.7a (2026-11-06). A regeneration shield can still replace
// destruction after the Aura that supplied it was sacrificed.
#[test]
fn regenerate_the_last_host() {
    let seal = aura(
        "A:AB$ Regenerate | Cost$ Sac<1/CARDNAME> | Defined$ Enchanted | SpellDescription$ Text.",
    );
    let cut = card(
        "Test Fell",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&seal, &cut]);
    let host = sc.card(P1, Zone::Battlefield, "Test Golem");
    let id = sc.card(P0, Zone::Battlefield, "Test Woven Seal");
    sc.attach(id, host);
    sc.card(P0, Zone::Hand, "Test Fell");
    let mut s = Script::new(sc.build());
    s.cast("Test Fell").target_object(host).pay();
    s.activate("Test Woven Seal").pass_all().pass_all();
    assert!(s.st.object(host).tapped);
}

// The original source, not a granted ability's bearer, is an Aura. The
// battlefield context and the attachment kind must fit the Defined form.
#[test]
fn unsupported_host_contexts_remain_blocked() {
    let bad =
        |what: &str| format!("A:AB$ Tap | Cost$ 1 | Defined$ {what} | SpellDescription$ Text.");
    let blocked = |text: &str, why: &str| {
        let b = forge_test_blockers(text);
        assert!(b.iter().any(|s| s == why), "{why}: {b:?}");
    };
    blocked(&aura(&bad("Equipped")), "defined:card Equipped");
    blocked(&aura(&bad("EnchantedBy")), "defined:card EnchantedBy");
    blocked(
        &card("Test Gloves", "Artifact Equipment", &bad("Enchanted")),
        "defined:card Enchanted",
    );
    blocked(
        &card("Test Paper", "Artifact", &bad("Equipped")),
        "defined:card Equipped",
    );
    blocked(
        &aura(
            "S:Mode$ Continuous | AffectedDefined$ Enchanted | AddAbility$ ABTap | Description$ Text.\n\
         SVar:ABTap:AB$ Tap | Cost$ 1 | Defined$ Enchanted | SpellDescription$ Text.",
        ),
        "defined:card Enchanted",
    );
    blocked(
        &aura(
            "A:AB$ Tap | Cost$ 1 Discard<1/CARDNAME> | ActivationZone$ Hand | Defined$ Enchanted | SpellDescription$ Text.",
        ),
        "defined:card Enchanted",
    );
}

// CR 603.10a, 608.2h (2026-11-06). The batch snapshots the attachment
// before the source leaves. The Aura sees its host die with it, or taps that
// host if the Aura left alone.
#[test]
fn a_departing_aura_sees_its_host_before_the_batch() {
    let seal = aura(
        "T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.EnchantedBy | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 3\n\
         T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ TrigTap | TriggerDescription$ Text.\n\
         SVar:TrigTap:DB$ Tap | Defined$ Enchanted",
    );
    for both in [false, true] {
        let types = if both {
            "Creature,Enchantment"
        } else {
            "Enchantment"
        };
        let sweep = card(
            "Test Clear",
            "Sorcery",
            &format!("A:SP$ DestroyAll | ValidCards$ {types} | SpellDescription$ Text."),
        );
        let mut sc = scenario(&[&seal, &sweep]);
        let host = sc.card(P1, Zone::Battlefield, "Test Golem");
        let id = sc.card(P0, Zone::Battlefield, "Test Woven Seal");
        sc.attach(id, host);
        sc.card(P0, Zone::Hand, "Test Clear");
        let mut s = Script::new(sc.build());
        s.cast("Test Clear").pay().pass_all();
        if matches!(s.decision().prim, engine_core::Primitive::Order) {
            s.respond(engine_core::Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), if both { 2 } else { 1 });
        while !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(s.st.player(P0).life, if both { 23 } else { 20 });
        if !both {
            assert!(s.st.object(host).tapped);
        }
    }
}

// CR 303.4m (2026-11-06). The host need not be a creature.
#[test]
fn an_enchanted_land_uses_its_own_host_name() {
    let seal = card(
        "Test Root Rune",
        "Enchantment Aura",
        "K:Enchant:Land\nA:AB$ Tap | Cost$ 1 | Defined$ AttachedBy Self | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&seal]);
    let land = sc.card(P1, Zone::Battlefield, "Forest");
    let id = sc.card(P0, Zone::Battlefield, "Test Root Rune");
    sc.attach(id, land);
    let mut s = Script::new(sc.build());
    let def = s.st.card_def(id);
    assert!(
        def.abilities
            .iter()
            .any(|a| ability_text(def, a) == "{1}: Tap enchanted land.")
    );
    s.activate("Test Root Rune").pay().pass_all();
    assert!(s.st.object(land).tapped);
}
