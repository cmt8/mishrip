//! D-738. One combined token count across chosen opponents.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Summon Guards";
const SPELL: &str = "Name:Test Summon Guards\nManaCost:W\nTypes:Instant\nK:Strive:1 W\n\
A:SP$ Token | TokenAmount$ N | TokenScript$ test_guard | TokenOwner$ You | ValidTgts$ Opponent | TargetMin$ 0 | TargetMax$ Seats | SpellDescription$ Text.\n\
SVar:N:Count$Valid Creature.TargetedPlayerCtrl\nSVar:Seats:PlayerCountOpponents$Amount\nOracle:Text.";
const TOKEN: &str = "Name:Test Guard\nManaCost:no cost\nTypes:Creature Soldier\nPT:1/1\nOracle:";
const FOX: &str = "Name:Test Short Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const BOUNCE: &str = "Name:Test Withdraw\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Safe Path\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn cast() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[SPELL, FOX, BOUNCE, SHIELD], &[("test_guard", TOKEN)]),
        738,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 4);
        sc.card(p, Battlefield, "Test Short Fox");
    }
    sc.card(C, Battlefield, "Test Short Fox");
    sc.cards(A, Battlefield, &["Plains"; 3]);
    sc.cards(A, Hand, &[NAME, "Test Withdraw"]);
    sc.card(B, Hand, "Test Safe Path");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("any number of target opponents")
            && text.contains("creatures those opponents control"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(s.options().len(), 3);
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Player(A)
    }));
    s
}
fn count(s: &Script) -> usize {
    let tokens: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .map(|&id| s.st.object(id))
            .filter(|o| o.is_token)
            .collect();
    assert!(tokens.iter().all(|o| o.owner == A));
    tokens.len()
}
#[test]
fn count_legal_opponents_only_and_recount_after_responses() {
    for changes in 0..=2 {
        let mut s = cast();
        s.target_player(B).target_player(C).pay();
        if changes > 0 {
            let fox = s.find(C, Battlefield, "Test Short Fox").unwrap();
            s.cast("Test Withdraw").target_object(fox).pass_all();
        }
        if changes > 1 {
            s.pass().cast("Test Safe Path").pass_all();
        }
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            assert_eq!(count(game), 3 - changes);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn no_targets_means_no_tokens() {
    let mut s = cast();
    s.respond(Response::Pick(Vec::new())).pay().pass_all();
    assert_eq!(count(&s), 0);
}
#[test]
fn require_matching_players_and_the_correct_recipient() {
    for bad in [
        SPELL.replace("TokenOwner$ You", "TokenOwner$ Targeted"),
        SPELL.replace("PlayerCountOpponents", "PlayerCountPlayers"),
        SPELL.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        SPELL.replace("Creature.TargetedPlayerCtrl", "Creature.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-664. Choose one player, not a group of opponents.
const RESCUE: &str = "Name:Test Guard Rally\nManaCost:0\nTypes:Instant\n\
A:SP$ Charm | MinCharmNum$ 1 | CharmNum$ Count$Compare X GE1.2.1 | Choices$ Guards,Burn | AdditionalDescription$ If you control a commander as you cast this spell, you may choose both.\n\
SVar:Guards:DB$ Pump | ValidTgts$ Player | SubAbility$ Make | SpellDescription$ Text.\n\
SVar:Make:DB$ Token | TokenAmount$ Y | TokenScript$ test_guard | TokenOwner$ You\n\
SVar:Burn:DB$ DealDamage | ValidTgts$ Creature | NumDmg$ Z | SpellDescription$ Text.\n\
SVar:X:Count$Valid Card.IsCommander+YouCtrl\nSVar:Y:Count$Valid Creature.TargetedPlayerCtrl\nSVar:Z:Count$Valid Creature.YouCtrl\n\
Oracle:Choose one. If you control a commander as you cast this spell, you may choose both instead.\\n• Create guards equal to the number of creatures target player controls.\\n• Deal damage to target creature equal to the number of creatures you control.";
#[test]
fn count_one_player_only_then_a_later_mode_sees_the_tokens() {
    const CAP: &str =
        "Name:Test Guard Captain\nManaCost:1\nTypes:Legendary Creature Soldier\nPT:1/1\nOracle:";
    for (player, shield, n) in [(A, false, 1), (B, false, 2), (B, true, 0), (C, false, 0)] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[RESCUE, FOX, CAP, SHIELD], &[("test_guard", TOKEN)]),
            664,
        );
        for p in [A, B, C] {
            sc.library(p, "Forest", 10);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.commander(A, Battlefield, "Test Guard Captain");
        let fox = sc.card(B, Battlefield, "Test Short Fox");
        sc.card(B, Battlefield, "Test Short Fox");
        sc.card(B, Hand, "Test Safe Path");
        let spell = sc.card(A, Hand, "Test Guard Rally");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("creatures target player controls"), "{text}");
        s.cast("Test Guard Rally")
            .respond(Response::Pick(vec![0, 1]))
            .target_player(player)
            .target_object(fox);
        if shield {
            s.pass().cast("Test Safe Path").pass_all();
        }
        s.pass_all();
        assert_eq!(count(&s), n);
        assert_eq!(s.st.objects.contains_key(&fox), n == 0);
    }
}
#[test]
fn a_placeholder_target_cannot_hide_an_extra_instruction() {
    for bad in [
        RESCUE.replace("TokenOwner$ You", "TokenOwner$ Targeted"),
        RESCUE.replace("ValidTgts$ Player", "ValidTgts$ Player | NumAtt$ 1"),
        RESCUE.replace(
            "Creature.TargetedPlayerCtrl",
            "Creature.TargetedPlayerCtrl+attacking",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
