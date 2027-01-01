//! D-1805. See docs/rules-notes/d1805-action-cost-bans.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    mana::ManaType::{Black, Blue, Red},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const BAN: &str = "Name:Test Truce\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ CantPayLife | ValidPlayer$ Player | ValidCause$ Spell,Activated | ForCost$ True | Description$ Text.\n\
S:Mode$ CantSacrifice | ValidCard$ Creature | ValidCause$ Spell,Activated | ForCost$ True | Secondary$ True | Description$ Text.\nOracle:Text.";
const EXCEPT: &str = "Name:Test Truce\nManaCost:1\nTypes:Artifact\n\
S:Mode$ CantPayLife | ValidPlayer$ Player | ValidCause$ Spell,Activated.!ManaAbility | ForCost$ True | Description$ Text.\nOracle:Text.";
const PET: &str = "Name:Test Winter Spirit\nManaCost:1\nTypes:Creature Spirit\nPT:2/2\n\
A:AB$ Draw | Cost$ Sac<1/CARDNAME> | NumCards$ 1 | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const ALTAR: &str = "Name:Test Bench\nManaCost:1\nTypes:Artifact\n\
A:AB$ Draw | Cost$ Sac<1/Creature> | NumCards$ 1 | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const EDICT: &str = "Name:Test Court Edict\nManaCost:0\nTypes:Instant\nA:SP$ Sacrifice | Defined$ You | SacValid$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BLOOD: &str = "Name:Test Ruby\nManaCost:1\nTypes:Artifact\n\
A:AB$ Draw | Cost$ PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const TRADE: &str = "Name:Test Bargain\nManaCost:0\nTypes:Sorcery\nA:SP$ Draw | Cost$ 0 Sac<1/Creature> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Cut\nManaCost:0\nTypes:Sorcery\nA:SP$ Draw | Cost$ 0 PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Mask\nManaCost:BP\nTypes:Artifact\nOracle:";
const INK: &str = "Name:Test Ink\nManaCost:B\nTypes:Artifact\nOracle:";
const SEAL: &str = "Name:Test Seal\nManaCost:R\nTypes:Artifact\nOracle:";
const TIDE: &str = "Name:Test Tide\nManaCost:U\nTypes:Artifact\nOracle:";
const GRANT: &str = "Name:Test Umber Gate\nManaCost:B\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ PayLifeInsteadOf:B | Description$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Well\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ B T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";

fn scene(ban: &str, extra: &[&str]) -> Scenario {
    let mut scripts = vec![
        ban, PET, ALTAR, EDICT, BLOOD, TRADE, CUT, DUST, MASK, INK, SEAL, TIDE, GRANT, WELL,
    ];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&scripts, &[]),
        1805,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

#[test]
fn a_global_ban_applies_to_own_and_opposing_sources_until_it_leaves() {
    for owner in [A, B] {
        let mut sc = scene(BAN, &[]);
        let ban = sc.card(owner, Battlefield, "Test Truce");
        sc.cards(
            A,
            Battlefield,
            &["Test Winter Spirit", "Test Bench", "Test Ruby"],
        );
        let spells = [
            "Test Cut",
            "Test Bargain",
            "Test Mask",
            "Test Ink",
            "Test Seal",
        ];
        sc.cards(A, Hand, &spells);
        sc.card(A, Hand, "Test Dust");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(ban)).join(" ");
        assert!(
            text.contains("can't pay life") && text.contains("can't sacrifice creatures"),
            "{text}"
        );
        for name in spells {
            assert!(!s.can_cast(name), "{name}");
        }
        assert!(!s.has(|_, o| matches!(
            o,
            OptionDesc::ActivateAbility { .. } | OptionDesc::TapForMana { .. }
        )));
        s.cast("Test Dust").target_object(ban).pass_all();
        for name in spells {
            assert!(s.can_cast(name), "{name}");
        }
        for name in ["Test Winter Spirit", "Test Bench", "Test Ruby"] {
            let id = s.find(A, Battlefield, name).unwrap();
            assert!(
                s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
            );
            assert!(s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id)));
        }
    }
}

#[test]
fn land_creatures_and_noncreature_artifacts_follow_their_current_types() {
    for (kind, allowed) in [("Artifact", true), ("Land Creature Spirit", false)] {
        let script = PET
            .replace("Creature Spirit", kind)
            .replace("Winter Spirit", "Gray Stone");
        let script = if kind == "Artifact" {
            script.replace("PT:2/2\n", "")
        } else {
            script.replace("ManaCost:1", "ManaCost:no cost")
        };
        for (filter, legal) in [("Creature", allowed), ("Permanent.nonLand", !allowed)] {
            let ban = BAN.replace("ValidCard$ Creature", &format!("ValidCard$ {filter}"));
            let mut sc = scene(&ban, &[&script]);
            sc.cards(A, Battlefield, &["Test Gray Stone", "Test Truce"]);
            sc.card(A, Hand, "Test Ink");
            let mut s = Script::new(sc.build());
            assert_eq!(s.can_cast("Test Ink"), legal, "{filter} {kind}");
            assert_eq!(
                s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })),
                legal
            );
            if legal {
                s.cast("Test Ink").tap("Test Gray Stone", Black).pass_all();
                assert!(s.find(A, Graveyard, "Test Gray Stone").is_some());
                assert!(s.find(A, Battlefield, "Test Ink").is_some());
            }
        }
    }
}

#[test]
fn a_mana_exception_does_not_relax_the_outer_spell_or_nonmana_ability() {
    let mut sc = scene(EXCEPT, &[]);
    sc.cards(A, Battlefield, &["Test Truce", "Test Ruby"]);
    sc.cards(A, Hand, &["Test Cut", "Test Seal", "Test Mask"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Cut"));
    assert!(!s.can_cast("Test Mask"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    s.cast("Test Seal").tap("Test Ruby", Red).pass_all();
    assert_eq!(s.st.player(A).life, 19);
}

#[test]
fn life_in_place_of_black_mana_checks_the_actual_payment() {
    for (ban, legal) in [(BAN, false), (EXCEPT, true)] {
        let mut sc = scene(ban, &[]);
        sc.cards(
            A,
            Battlefield,
            &["Test Umber Gate", "Test Truce", "Test Well"],
        );
        sc.cards(A, Hand, &["Test Ink", "Test Tide"]);
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Ink"));
        assert_eq!(s.can_cast("Test Tide"), legal);
        if legal {
            s.cast("Test Tide").tap("Test Well", Blue).pass_all();
            assert_eq!(s.st.player(A).life, 18);
        }
    }
}

#[test]
fn a_resolving_effect_can_still_require_sacrifice_or_offer_a_payment() {
    let offer = "Name:Test Desk\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:AB$ Draw | Cost$ PayLife<2> | Defined$ You | NumCards$ 1\nOracle:Text.";
    let mut sc = scene(BAN, &[offer]);
    sc.cards(A, Battlefield, &["Test Winter Spirit", "Test Truce"]);
    sc.cards(A, Hand, &["Test Court Edict", "Test Desk"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Desk").pass_all().pass_all();
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("pay", |_, o| matches!(o, OptionDesc::Accept));
        assert_eq!(g.st.player(A).life, 18);
        g.cast("Test Court Edict").pass_all();
        g.respond(engine_core::Response::Pick(vec![0]));
        assert!(g.find(A, Graveyard, "Test Winter Spirit").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn reject_different_causes_scopes_zones_and_subjects() {
    for script in [
        BAN.replace("Spell,Activated", "Spell"),
        BAN.replace("ValidPlayer$ Player", "ValidPlayer$ You"),
        BAN.replace("ForCost$ True", "ForCost$ False"),
        BAN.replace("ValidCard$ Creature", "ValidCard$ Artifact"),
        BAN.replace("ForCost$ True", "ForCost$ True | ActiveZones$ Graveyard"),
        BAN.replace("Secondary$ True", "Condition$ PlayerTurn"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

#[test]
fn exile_is_still_a_legal_mana_ability_cost() {
    let tree = "Name:Test Gate Tree\nManaCost:1\nTypes:Enchantment\n\
A:AB$ Mana | Cost$ Exile<1/Creature> | Produced$ Any | Amount$ X | RestrictValid$ Spell.Creature | SpellDescription$ Text.\n\
SVar:X:Exiled$CardManaCost/Plus.1\nOracle:Text.";
    let cat = "Name:Test Copper Lion\nManaCost:1 U\nTypes:Creature Cat\nPT:3/2\nOracle:";
    let mut sc = scene(BAN, &[tree, cat]);
    sc.cards(A, Battlefield, &["Test Gate Tree", "Test Truce"]);
    let pet = sc.card(A, Battlefield, "Test Winter Spirit");
    sc.card(A, Hand, "Test Copper Lion");
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Lion")
        .tap("Test Gate Tree", Blue)
        .pick("exile pet", |_, o| *o == OptionDesc::Card { card: pet })
        .pay()
        .pass_all();
    assert!(s.find(A, Exile, "Test Winter Spirit").is_some());
    assert!(s.find(A, Battlefield, "Test Copper Lion").is_some());
}

#[test]
fn a_cost_on_a_resolving_trigger_may_sacrifice_a_creature() {
    let offer = "Name:Test Reading Post\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:AB$ Draw | Cost$ Sac<1/Creature> | Defined$ You | NumCards$ 1\nOracle:Text.";
    let mut sc = scene(BAN, &[offer]);
    sc.card(B, Battlefield, "Test Truce");
    let pet = sc.card(A, Battlefield, "Test Winter Spirit");
    sc.card(A, Hand, "Test Reading Post");
    let mut s = Script::new(sc.build());
    s.cast("Test Reading Post")
        .pass_all()
        .pass_all()
        .pick("pay", |_, o| matches!(o, OptionDesc::Accept))
        .pick("sacrifice pet", |_, o| *o == OptionDesc::Card { card: pet });
    assert!(s.find(A, Graveyard, "Test Winter Spirit").is_some());
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
}
