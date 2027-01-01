//! D-946. See docs/rules-notes/d946-linked-returns.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const GATE: &str = "Name:Test Mist Gate\nManaCost:4\nTypes:Artifact\n\
 R:Event$ Moved | ValidLKI$ Creature.OppCtrl | Origin$ Battlefield | Destination$ Graveyard | ActiveZones$ Battlefield | ReplaceWith$ Store | Description$ Text.\n\
 SVar:Store:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | Hidden$ True\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Open | TriggerDescription$ Text.\n\
 SVar:Open:DB$ ChangeZoneAll | Origin$ Exile | Destination$ Battlefield | ChangeType$ Creature.ExiledWithSource | GainControl$ True | RememberChanged$ True | SubAbility$ Weaken\n\
 SVar:Weaken:DB$ PumpAll | KW$ Decayed | Duration$ Permanent | ValidCards$ Card.IsRemembered | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Bring them to the battlefield under your control.";
const CRAB: &str = "Name:Test Mist Crab\nManaCost:2 U\nTypes:Creature Crab\nPT:2/2\nK:etbCounter:P1P1:1\nOracle:Text.";
const KILL: &str = "Name:Test Mist Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Gate Recall\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

fn scene(extra: &[&str]) -> (Scenario, ObjectId) {
    let mut scripts = vec![GATE, CRAB, KILL, BLINK];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &[]),
        946,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(B, Step::End);
    let gate = sc.card(A, Field, "Test Mist Gate");
    (sc, gate)
}

fn upkeep(s: &mut Script) {
    for _ in 0..5 {
        if s.st.turn.active == A && s.st.turn.step == Step::Upkeep {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn cr_607_2b_611_2c_only_cards_exiled_by_this_replacement_return() {
    let (mut sc, gate) = scene(&[]);
    let separate = sc.card(B, Exile, "Test Mist Crab");
    let mine = sc.card(A, Field, "Test Mist Crab");
    let victims = sc.cards(B, Field, &["Test Mist Crab"; 2]);
    sc.cards(B, Hand, &["Test Mist Cut"; 3]);
    sc.card(A, Hand, "Test Gate Recall");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gate)).join(" ");
    assert!(
        text.contains(
            "all creature cards exiled with this artifact onto the battlefield under your control"
        ) && text.contains("those creatures gain decayed"),
        "{text}"
    );
    for id in [victims[0], mine, victims[1]] {
        s.cast("Test Mist Cut").target_object(id).pay().pass_all();
    }
    assert!(s.find(A, Graveyard, "Test Mist Crab").is_some());
    upkeep(&mut s);
    s.pass_all();
    assert_eq!(s.st.zones.exile, vec![separate]);
    let returned: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).owner == B)
            .collect();
    assert_eq!(returned.len(), 2);
    for &id in &returned {
        let c = chars(&s.st, id);
        assert_eq!(c.controller, A);
        assert!(c.has(Keyword::Decayed));
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    }
    s.cast("Test Gate Recall")
        .target_object(returned[0])
        .pay()
        .pass_all();
    let fresh =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).owner == B && id != returned[1])
            .unwrap();
    assert!(!chars(&s.st, fresh).has(Keyword::Decayed));
    assert!(chars(&s.st, returned[1]).has(Keyword::Decayed));
}

#[test]
fn cr_400_7_the_source_of_a_pending_trigger_keeps_its_link_but_a_new_object_has_none() {
    for after_trigger in [false, true] {
        let (mut sc, gate) = scene(&[]);
        let crab = sc.card(B, Field, "Test Mist Crab");
        sc.card(B, Hand, "Test Mist Cut");
        sc.card(if after_trigger { A } else { B }, Hand, "Test Gate Recall");
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Cut").target_object(crab).pay().pass_all();
        if after_trigger {
            upkeep(&mut s);
        }
        s.cast("Test Gate Recall")
            .target_object(gate)
            .pay()
            .pass_all();
        assert_ne!(s.find(A, Field, "Test Mist Gate"), Some(gate));
        if !after_trigger {
            upkeep(&mut s);
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.find(B, Field, "Test Mist Crab").is_some(), after_trigger);
            assert_eq!(g.find(B, Exile, "Test Mist Crab").is_some(), !after_trigger);
        }
    }
}

#[test]
fn cr_616_a_competing_unlinked_replacement_does_not_create_a_link() {
    let ward = "Name:Test Other Gate\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ValidLKI$ Creature.OppCtrl | Origin$ Battlefield | Destination$ Graveyard | ActiveZones$ Battlefield | ReplaceWith$ Other | Description$ Text.\n\
 SVar:Other:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | Hidden$ True\nOracle:Text.";
    let (mut sc, _) = scene(&[ward]);
    let other = sc.card(A, Field, "Test Other Gate");
    sc.card(B, Field, "Test Mist Crab");
    sc.card(B, Hand, "Test Mist Cut");
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Cut")
        .target("Test Mist Crab")
        .pay()
        .pass_all();
    assert_ne!(s.kind(), ChoiceKind::Priority);
    s.pick(
        "other replacement",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==other),
    );
    upkeep(&mut s);
    s.pass_all();
    assert!(s.find(B, Exile, "Test Mist Crab").is_some());
}

#[test]
fn reject_missing_or_ambiguous_pairs_and_unmodeled_restrictions() {
    let replacement = GATE.lines().find(|l| l.starts_with("R:")).unwrap();
    for card in [
        GATE.replace(replacement, ""),
        GATE.replace(replacement, &format!("{replacement}\n{replacement}")),
        GATE.replace("Creature.ExiledWithSource", "Creature.IsRemembered"),
        GATE.replace("GainControl$ True", "GainControl$ False"),
        GATE.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        GATE.replace(
            "GainControl$ True",
            "GainControl$ True | FutureConstraint$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

const VAULT: &str = "Name:Test Dune Vault\nManaCost:no cost\nTypes:Land Desert\n\
 A:AB$ ChangeZone | Cost$ 0 | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\n\
 A:AB$ ChangeZoneAll | Cost$ 4 T Sac<1/CARDNAME> | ChangeType$ Creature.ExiledWithSource | Origin$ Exile | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Exile target creature you control. Return the creature cards to the battlefield under their owners' control.";
fn vault_game(extra: &[&str]) -> Scenario {
    let mut scripts = vec![VAULT, CRAB, BLINK];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&scripts, &[]),
        1500,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Field, &["Forest"; 4]);
    sc
}

fn vault_action(s: &mut Script, vault: ObjectId, index: u16) {
    s.pick("vault activation", |_, o| {
        matches!(o,OptionDesc::ActivateAbility{source,ability,..}
        if *source==vault && ability.index==index)
    });
}

#[test]
fn cr_607_2a_sacrificed_source_releases_only_its_creature_cards_to_their_owners() {
    const TAKE: &str = "Name:Test Sun Lure\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    const STONE: &str = "Name:Test Quiet Stone\nManaCost:2\nTypes:Artifact\n\
    A:AB$ Animate | Cost$ 0 | Defined$ Self | Types$ Creature | Power$ 2 | Toughness$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = vault_game(&[TAKE, STONE]);
    let vault = sc.card(A, Field, "Test Dune Vault");
    let other = sc.card(A, Field, "Test Dune Vault");
    let mine = sc.card(A, Field, "Test Mist Crab");
    let theirs = sc.card(B, Field, "Test Mist Crab");
    let separate = sc.card(A, Field, "Test Mist Crab");
    let stone = sc.card(A, Field, "Test Quiet Stone");
    sc.card(A, Hand, "Test Sun Lure");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(vault)).join(" ");
    assert!(words.contains("under their owners' control"), "{words}");
    vault_action(&mut s, vault, 0);
    assert!(!s.has(|_,o|matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(id)} if *id==theirs)));
    s.target_object(mine).pay().pass_all();
    s.cast("Test Sun Lure")
        .target_object(theirs)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, theirs).controller, A);
    vault_action(&mut s, vault, 0);
    s.target_object(theirs).pay().pass_all();
    vault_action(&mut s, other, 0);
    s.target_object(separate).pay().pass_all();
    s.activate("Test Quiet Stone").pass_all();
    vault_action(&mut s, vault, 0);
    s.target_object(stone).pay().pass_all();
    assert_eq!(s.st.zones.exile.len(), 4);
    vault_action(&mut s, vault, 1);
    s.pay();
    assert!(s.find(A, Graveyard, "Test Dune Vault").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert_eq!(game.st.zones.exile.len(), 2);
        assert!(game.find(A, Exile, "Test Quiet Stone").is_some());
        assert!(game.find(A, Exile, "Test Mist Crab").is_some());
        let mut owners = Vec::new();
        for &id in &game.st.zones.battlefield {
            if game.name(id) == "Test Mist Crab" {
                let who = game.st.object(id).owner;
                assert_eq!(chars(&game.st, id).controller, who);
                assert_eq!(game.st.object(id).counters_of(CounterKind::PlusOne), 1);
                owners.push(who);
            }
        }
        assert_eq!(owners.len(), 2);
        assert!(owners.contains(&A) && owners.contains(&B));
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}

#[test]
fn cr_400_7_a_blinked_land_loses_its_earlier_link() {
    let mut sc = vault_game(&[]);
    let vault = sc.card(A, Field, "Test Dune Vault");
    sc.card(A, Field, "Test Mist Crab");
    sc.card(A, Hand, "Test Gate Recall");
    let mut s = Script::new(sc.build());
    vault_action(&mut s, vault, 0);
    s.target("Test Mist Crab").pay().pass_all();
    s.cast("Test Gate Recall")
        .target_object(vault)
        .pay()
        .pass_all();
    let new = s.find(A, Field, "Test Dune Vault").unwrap();
    assert_ne!(vault, new);
    vault_action(&mut s, new, 1);
    s.pay().pass_all();
    assert!(s.find(A, Exile, "Test Mist Crab").is_some());
}

#[test]
fn reject_unpaired_or_ambiguous_owner_returns() {
    for bad in [
        VAULT.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        VAULT.replace("Creature.YouCtrl", "Creature"),
        VAULT.replace("Origin$ Battlefield", "Origin$ Graveyard"),
        VAULT.replace("Creature.ExiledWithSource", "Card.ExiledWithSource"),
        VAULT.replace(
            "A:AB$ ChangeZoneAll",
            &format!("{}\nA:AB$ ChangeZoneAll", VAULT.lines().nth(3).unwrap()),
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
