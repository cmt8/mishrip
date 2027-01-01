//! D-207. Auras created on a specified host and the Role state-based action.
//! See docs/rules-notes/d207-role-tokens.md.

use card_model::Keyword;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{Event, GameConfig, ObjectId, PlayerId, Response, step};
use harness::script::Script;
use harness::{forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOKENS: [(&str, &str); 3] = [
    (
        "test_mask",
        "Name:Test Mask\nManaCost:no cost\nTypes:Enchantment Aura Role\nK:Enchant:Creature\n\
        S:Mode$ Continuous | Affected$ Creature.EnchantedBy | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Trample | Description$ Text.\nOracle:Text.",
    ),
    (
        "test_shape",
        "Name:Test Shape\nManaCost:no cost\nTypes:Enchantment Aura Role\nK:Enchant:Creature\n\
        S:Mode$ Continuous | Affected$ Creature.EnchantedBy | SetPower$ 1 | SetToughness$ 1 | Description$ Text.\nOracle:Text.",
    ),
    (
        "test_bear",
        "Name:Test Brown Bear\nManaCost:no cost\nTypes:Creature Bear\nPT:2/2\nOracle:",
    ),
];
const MASK: &str = "Name:Test Maskmaker\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | SubAbility$ Make | SpellDescription$ Text.\n\
    SVar:Make:DB$ Token | TokenScript$ test_mask | TokenOwner$ You | AttachedTo$ Targeted\nOracle:Text.";
const SHAPE: &str = "Name:Test Shaper\nManaCost:0\nTypes:Instant\n\
    A:SP$ Tap | ValidTgts$ Creature | SubAbility$ Make | SpellDescription$ Text.\n\
    SVar:Make:DB$ Token | TokenScript$ test_shape | AttachedTo$ Targeted\nOracle:Text.";
const SELF: &str = "Name:Test Actor\nManaCost:0\nTypes:Creature Human\nPT:2/3\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Make | TriggerDescription$ Text.\n\
    SVar:Make:DB$ Token | TokenScript$ test_mask | AttachedTo$ Self\nOracle:Text.";
const BEAR: &str = "Name:Test Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const BOUNCE: &str = "Name:Test Jump\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![MASK, SHAPE, BEAR, BOUNCE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &TOKENS),
        207,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.cards(p, Zone::Hand, &["Test Maskmaker", "Test Shaper"]);
    }
    sc
}

fn attached(s: &Script, host: ObjectId) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).attached_to == Some(host))
        .collect()
}

fn size(s: &Script, host: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, host);
    (c.power.unwrap(), c.toughness.unwrap())
}

fn created(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::TokenCreated { .. }))
}

#[test]
fn the_second_link_attaches_without_retargeting() {
    let mut sc = scene(&[]);
    let host = sc.card(B, Zone::Battlefield, "Test Cub");
    let other = sc.card(A, Zone::Battlefield, "Test Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Maskmaker").target_object(host).pass_all();
    assert_eq!(created(&s), 1);
    assert!(attached(&s, other).is_empty());
    let role = attached(&s, host)[0];
    assert_eq!(s.st.object(role).owner, A);
    assert!(chars(&s.st, host).has(Keyword::Trample));
    assert_eq!(size(&s, host), (5, 3));
    assert_eq!(s.count(|e| matches!(e, Event::Attached { .. })), 1);
}

#[test]
fn the_newest_role_from_each_player_survives() {
    let mut sc = scene(&[]);
    let host = sc.card(A, Zone::Battlefield, "Test Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Maskmaker").target_object(host).pass_all();
    let first = attached(&s, host)[0];
    s.cast("Test Shaper").target_object(host).pass_all();
    assert_eq!(attached(&s, host).len(), 1);
    assert!(!s.st.objects.contains_key(&first));
    assert!(!chars(&s.st, host).has(Keyword::Trample));
    assert_eq!(size(&s, host), (3, 1));
    s.pass()
        .cast("Test Maskmaker")
        .target_object(host)
        .pass_all();
    assert_eq!(attached(&s, host).len(), 2);
    assert_eq!(size(&s, host), (6, 2));
    assert!(chars(&s.st, host).has(Keyword::Trample));
    s.pass().cast("Test Shaper").target_object(host).pass_all();
    assert_eq!(attached(&s, host).len(), 2);
    assert!(!chars(&s.st, host).has(Keyword::Trample));
}

#[test]
fn no_aura_is_created_if_the_host_left_before_the_trigger_resolves() {
    let mut sc = scene(&[SELF]);
    sc.cards(A, Zone::Hand, &["Test Actor", "Test Jump"]);
    sc.card(B, Zone::Battlefield, "Test Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Actor").pass_all();
    let host = s.find(A, Zone::Battlefield, "Test Actor").unwrap();
    s.cast("Test Jump")
        .target_object(host)
        .pass_all()
        .pass_all();
    assert_eq!(created(&s), 0);
    assert!(s.find(A, Zone::Hand, "Test Actor").is_some());
}

#[test]
fn shroud_allows_the_non_targeting_attachment_but_protection_prevents_it() {
    for (ability, expected) in [("Shroud", 1), ("Protection:Enchantment:enchantments", 0)] {
        let actor = SELF.replace("PT:2/3", &format!("PT:2/3\nK:{ability}"));
        let mut sc = scene(&[&actor]);
        sc.card(A, Zone::Hand, "Test Actor");
        sc.card(B, Zone::Battlefield, "Test Cub");
        let mut s = Script::new(sc.build());
        s.cast("Test Actor").pass_all().pass_all();
        let host = s.find(A, Zone::Battlefield, "Test Actor").unwrap();
        assert_eq!(created(&s), expected);
        assert_eq!(attached(&s, host).len(), expected);
    }
}

#[test]
fn take_the_new_identity_of_a_returned_target() {
    let recall = "Name:Test Encore\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SubAbility$ Role | SpellDescription$ Text.\n\
        SVar:Role:DB$ Token | TokenScript$ test_mask | AttachedTo$ Targeted\nOracle:Text.";
    let mut sc = scene(&[recall]);
    sc.card(A, Zone::Hand, "Test Encore");
    let old = sc.card(A, Zone::Graveyard, "Test Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Encore").target_object(old).pass_all();
    let fresh = s.find(A, Zone::Battlefield, "Test Cub").unwrap();
    assert_ne!(old, fresh);
    assert_eq!(attached(&s, fresh).len(), 1);
    assert_eq!(size(&s, fresh), (3, 3));
}

#[test]
fn doubled_roles_both_attach_before_state_based_actions_and_a_substitute_keeps_no_host() {
    for (effect, count, retained) in [
        ("Amount", 2, 1),
        ("ReplaceToken | TokenScript$ test_bear", 1, 0),
    ] {
        let change = format!(
            "Name:Test Stage\nManaCost:0\nTypes:Enchantment\n\
            R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Enchantment.YouCtrl | ReplaceWith$ Change | Description$ Text.\n\
            SVar:Change:DB$ ReplaceToken | Type$ {effect}\nOracle:Text."
        );
        let mut sc = scene(&[&change]);
        sc.card(A, Zone::Battlefield, "Test Stage");
        let host = sc.card(A, Zone::Battlefield, "Test Cub");
        let mut s = Script::new(sc.build());
        s.cast("Test Maskmaker").target_object(host).pass();
        let mut loaded = load_json(&save_json(&s.st)).unwrap();
        let pass = s
            .options()
            .iter()
            .position(|o| matches!(o, engine_core::OptionDesc::Pass))
            .unwrap();
        step(&mut loaded, Response::Pick(vec![pass])).unwrap();
        s.pass();
        assert_eq!(loaded.state_hash(), s.st.state_hash());
        assert_eq!(created(&s), count);
        assert_eq!(attached(&s, host).len(), retained);
        assert_eq!(
            s.count(|e| matches!(e, Event::Attached { .. })),
            count * retained
        );
        if retained == 0 {
            assert!(s.find(A, Zone::Battlefield, "Test Brown Bear").is_some());
        }
    }
}

#[test]
fn reject_unsupported_hosts_and_unspecified_aura_attachments() {
    for invalid in [
        MASK.replace(" | AttachedTo$ Targeted", ""),
        MASK.replace("test_mask", "test_bear"),
        MASK.replace("AttachedTo$ Targeted", "AttachedTo$ TriggeredCardLKICopy"),
        MASK.replace("AttachedTo$ Targeted", "AttachedTo$ Unknown"),
        MASK.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        MASK.replace("TokenOwner$ You", "TokenAmount$ 2"),
        MASK.replace("TokenOwner$ You", "TokenAttacking$ True"),
    ] {
        let tokens = TOKENS.map(|(key, script)| (key.to_string(), script.to_string()));
        let lib =
            card_db::forge::Library::build(&[("invalid".into(), invalid.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{invalid}");
    }
}

#[test]
fn the_entering_creature_gets_the_role_chosen_for_it() {
    let hall = "Name:Test Hall\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.!token+YouCtrl | TriggerZones$ Battlefield | Execute$ Choose | TriggerDescription$ Text.\n\
        SVar:Choose:DB$ Charm | Choices$ Mask,Shape\n\
        SVar:Mask:DB$ Token | TokenScript$ test_mask | AttachedTo$ TriggeredCardLKICopy | SpellDescription$ Mask.\n\
        SVar:Shape:DB$ Token | TokenScript$ test_shape | AttachedTo$ TriggeredCardLKICopy | SpellDescription$ Shape.\nOracle:Text.";
    let mut sc = scene(&[hall]);
    sc.card(A, Zone::Battlefield, "Test Hall");
    sc.card(A, Zone::Hand, "Test Cub");
    let other = sc.card(B, Zone::Battlefield, "Test Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Cub").pass_all().mode(1).pass_all();
    let host = s.find(A, Zone::Battlefield, "Test Cub").unwrap();
    assert_eq!(size(&s, host), (1, 1));
    assert_eq!(attached(&s, host).len(), 1);
    assert!(attached(&s, other).is_empty());
}

#[test]
fn a_change_of_control_can_make_a_role_redundant() {
    let take = "Name:Test Transfer\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[take]);
    sc.card(A, Zone::Hand, "Test Transfer");
    let host = sc.card(A, Zone::Battlefield, "Test Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Maskmaker").target_object(host).pass_all();
    s.pass().cast("Test Shaper").target_object(host).pass_all();
    assert_eq!(attached(&s, host).len(), 2);
    let role = s.find(B, Zone::Battlefield, "Test Shape").unwrap();
    s.cast("Test Transfer").target_object(role).pass_all();
    assert_eq!(attached(&s, host), [role]);
    assert_eq!(s.st.object(role).owner, B);
    assert_eq!(chars(&s.st, role).controller, A);
}

#[test]
fn the_enchanted_by_suffix_preserves_the_other_tests_and_the_specific_host() {
    let aura = "Name:Test Cub Coat\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
        S:Mode$ Continuous | Affected$ Creature.Bear+EnchantedBy | AddPower$ 3 | Description$ Text.\nOracle:Text.";
    let other = "Name:Test Human\nManaCost:0\nTypes:Creature Human\nPT:2/2\nOracle:";
    for (name, power) in [("Test Cub", 5), ("Test Human", 2)] {
        let mut sc = scene(&[aura, other]);
        let coat = sc.card(A, Zone::Battlefield, "Test Cub Coat");
        let host = sc.card(B, Zone::Battlefield, name);
        let bear = sc.card(A, Zone::Battlefield, "Test Cub");
        sc.attach(coat, host);
        let s = Script::new(sc.build());
        assert_eq!(size(&s, host), (power, 2));
        assert_eq!(size(&s, bear), (2, 2));
    }
}

// D-224. An extra token follows the attachment instruction only when legal.
#[test]
fn an_added_equipment_can_attach_but_an_ineligible_creature_cannot() {
    for (key, expected) in [("test_gear", 2), ("test_bear", 1)] {
        let change = format!(
            "Name:Test Props\nManaCost:0\nTypes:Enchantment\n\
            R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Enchantment.YouCtrl | ReplaceWith$ Change | Description$ Text.\n\
            SVar:Change:DB$ ReplaceToken | Type$ AddToken | Amount$ 1 | TokenScript$ {key}\nOracle:Text."
        );
        let mut tokens = TOKENS.to_vec();
        tokens.push((
            "test_gear",
            "Name:Test Prop\nManaCost:no cost\nTypes:Artifact Equipment\nOracle:",
        ));
        let catalog = forge_test_catalog(&[BEAR, MASK, &change], &tokens);
        let mut sc = Scenario::new(GameConfig::commander(2), catalog, 224);
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.card(A, Zone::Hand, "Test Maskmaker");
        sc.card(A, Zone::Battlefield, "Test Props");
        let host = sc.card(B, Zone::Battlefield, "Test Cub");
        let mut s = Script::new(sc.build());
        s.cast("Test Maskmaker").target_object(host).pass_all();
        assert_eq!(created(&s), 2);
        assert_eq!(attached(&s, host).len(), expected);
        assert_eq!(s.count(|e| matches!(e, Event::Attached { .. })), expected);
    }
}

// D-227. The token instruction targets a host separately from its creator.
const DIRECT: &str = "Name:Test Mask Contest\nManaCost:0\nTypes:Instant\n\
    A:SP$ Token | TokenScript$ test_mask | TokenOwner$ You | AttachedTo$ Targeted | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Costume Change\nManaCost:0\nTypes:Instant\n\
    A:SP$ Tap | ValidTgts$ Creature | SubAbility$ Make | SpellDescription$ Text.\n\
    SVar:Make:DB$ Token | TokenScript$ test_mask | TokenOwner$ You | AttachedTo$ ThisTargetedCard | ValidTgts$ Creature.YouCtrl | TargetMin$ 0 | TargetMax$ 1\nOracle:Tap target creature. Create a Test Mask token attached to up to one target creature you control.";

#[test]
fn an_activated_ability_can_create_a_role_after_losing_its_source() {
    let artist = "Name:Test Artist\nManaCost:0\nTypes:Creature Human\nPT:1/1\n\
        A:AB$ Token | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature.Other | TokenScript$ test_shape | TokenOwner$ You | AttachedTo$ Targeted | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[artist]);
    sc.card(A, Zone::Battlefield, "Test Artist");
    let host = sc.card(B, Zone::Battlefield, "Test Cub");
    let mut s = Script::new(sc.build());
    s.activate("Test Artist").target_object(host);
    assert!(s.find(A, Zone::Graveyard, "Test Artist").is_some());
    s.pass_all();
    let role = attached(&s, host)[0];
    assert_eq!(s.st.object(role).owner, A);
    assert_eq!(chars(&s.st, role).controller, A);
    assert_eq!(size(&s, host), (1, 1));
}

#[test]
fn only_a_legal_target_permits_the_spell_and_a_departed_target_fizzles_it() {
    let hidden =
        "Name:Test Hidden Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nK:Shroud\nOracle:Text.";
    for legal in [false, true] {
        let mut sc = scene(&[DIRECT, hidden]);
        sc.cards(A, Zone::Hand, &["Test Mask Contest", "Test Jump"]);
        sc.card(A, Zone::Battlefield, "Test Hidden Bear");
        let host = legal.then(|| sc.card(B, Zone::Battlefield, "Test Cub"));
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Mask Contest"), legal);
        if let Some(host) = host {
            s.cast("Test Mask Contest").target_object(host);
            s.cast("Test Jump")
                .target_object(host)
                .pass_all()
                .pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
            assert_eq!(created(&s), 0);
        }
    }
}

#[test]
fn the_optional_host_is_independent_of_the_first_target() {
    for (choose, remove_first, remove_host) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        let mut sc = scene(&[TWO]);
        sc.cards(A, Zone::Hand, &["Test Costume Change", "Test Jump"]);
        let first = sc.card(B, Zone::Battlefield, "Test Cub");
        let host = sc.card(A, Zone::Battlefield, "Test Cub");
        let mut s = Script::new(sc.build());
        s.cast("Test Costume Change").target_object(first);
        if choose {
            s.target_object(host);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        if remove_first || remove_host {
            s.cast("Test Jump")
                .target_object(if remove_first { first } else { host })
                .pass_all();
        }
        s.pass_all();
        assert_eq!(created(&s), usize::from(choose && !remove_host));
        assert!(attached(&s, first).is_empty());
        if !remove_first {
            assert!(s.st.object(first).tapped);
        }
        if !remove_host {
            assert_eq!(attached(&s, host).len(), usize::from(choose));
        }
    }
}

#[test]
fn reject_ambiguity_between_target_and_creator_or_multiple_possible_hosts() {
    for invalid in [
        DIRECT.replace("TokenOwner$ You | ", ""),
        DIRECT.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        DIRECT.replace("ValidTgts$ Creature", "ValidTgts$ Player"),
        DIRECT.replace("ValidTgts$ Creature", "ValidTgts$ Any"),
        DIRECT.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        DIRECT.replace("test_mask", "test_bear"),
        DIRECT.replace("AttachedTo$ Targeted", "AttachedTo$ Self"),
        TWO.replace("ThisTargetedCard", "Targeted"),
    ] {
        let tokens = TOKENS.map(|(k, s)| (k.to_string(), s.to_string()));
        let lib =
            card_db::forge::Library::build(&[("invalid".into(), invalid.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{invalid}");
    }
}
