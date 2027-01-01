//! D-336. See docs/rules-notes/d336-other-opponents.md. Invented scripts.

use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::DamageTarget,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const CAT: &str =
    "Name:Test Crest\nManaCost:W\nTypes:Creature Cat\nPT:3/4\nK:Lifelink\nOracle:Text.";
const ENGINE: &str = "Name:Test Bell\nManaCost:1\nTypes:Artifact\n\
T:Mode$ DamageDone | ValidSource$ Creature.IsCommander+YouCtrl | ValidTarget$ Opponent | CombatDamage$ True | Execute$ Ripple | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Ripple:DB$ DamageAll | ValidPlayers$ OppNonTriggeredTarget | DamageSource$ TriggeredSource | NumDmg$ N\n\
SVar:N:TriggerCount$DamageAmount\nOracle:Whenever a commander you control deals combat damage to an opponent, it deals that much damage to each other opponent.";
const PREVENT: &str = "Name:Test Padding\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Depart\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn game(players: u8, bell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[CAT, bell, BOUNCE, PREVENT], &[]),
        336,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn swing(s: &mut Script) {
    for _ in 0..32 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        s.pass();
    }
    s.pick("attack B", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    for _ in 0..32 {
        if !s.st.stack.is_empty() || s.st.turn.step == Step::PostcombatMain {
            return;
        }
        s.pass();
    }
    panic!("no combat damage step");
}

fn hits(s: &Script, source: ObjectId, p: PlayerId, n: u32, combat: bool) -> usize {
    s.count(|e|matches!(e,Event::DamageDealt{source:by,amount,target:DamageTarget::Player(who),combat:is_combat}
        if (*by,*amount,*who,*is_combat)==(source,n,p,combat)))
}

#[test]
fn prevention_sets_the_amount_and_noncombat_damage_is_not_commander_damage() {
    let mut sc = game(4, ENGINE);
    let cat = sc.commander(A, Battlefield, "Test Crest");
    sc.card(A, Battlefield, "Test Bell");
    sc.card(A, Hand, "Test Padding");
    let mut s = Script::new(sc.build());
    let instance = s.st.object(cat).card_instance;
    s.cast("Test Padding").target_player(B).pay().pass_all();
    swing(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(hits(&s, cat, B, 2, true), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(B).commander_damage.get(&instance), Some(&2));
    for p in [C, D] {
        assert_eq!(s.st.player(p).life, 38);
        assert_eq!(hits(&s, cat, p, 2, false), 1);
        assert!(!s.st.player(p).commander_damage.contains_key(&instance));
    }
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 3);
}

#[test]
fn a_departed_enchanted_creature_keeps_its_last_known_lifelink() {
    let aura = ENGINE
        .replace(
            "Types:Artifact",
            "Types:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control",
        )
        .replace("Creature.IsCommander+YouCtrl", "Creature.EnchantedBy")
        .replace("a commander you control", "enchanted creature");
    let mut sc = game(3, &aura);
    let cat = sc.card(A, Battlefield, "Test Crest");
    let bell = sc.card(A, Battlefield, "Test Bell");
    sc.attach(bell, cat);
    sc.card(A, Hand, "Test Depart");
    let mut s = Script::new(sc.build());
    swing(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Depart").target_object(cat).pay().pass_all();
    assert!(s.find(A, Hand, "Test Crest").is_some());
    s.pass_all();
    assert_eq!(hits(&s, cat, C, 3, false), 1);
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.player(C).life, 37);
}

#[test]
fn a_duel_has_no_other_opponent() {
    let creature = ENGINE
        .replace("Types:Artifact", "Types:Creature Snake\nPT:3/3")
        .replace("Creature.IsCommander+YouCtrl", "Card.Self")
        .replace("DamageSource$ TriggeredSource | ", "")
        .replace("a commander you control", "this creature");
    let mut sc = game(2, &creature);
    let source = sc.card(A, Battlefield, "Test Bell");
    let mut s = Script::new(sc.build());
    swing(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(hits(&s, source, B, 3, true), 1);
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 1);
}

#[test]
fn no_damage_source_or_unique_recipient_is_invented() {
    for bad in [
        ENGINE.replace("DamageDone", "DamageDoneOnce"),
        ENGINE.replace("DamageDone", "DamageDealtOnce"),
        ENGINE.replace("ValidTarget$ Opponent", "ValidTarget$ Creature"),
        ENGINE.replace("DamageSource$ TriggeredSource", "DamageSource$ Targeted"),
        ENGINE.replace(
            "ValidPlayers$ OppNonTriggeredTarget",
            "ValidPlayers$ OppNonTriggeredTarget | ValidCards$ Creature",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_aura_on_a_creature_you_control_can_trade_combat_damage_for_a_discard() {
    let aura = "Name:Test Bell\nManaCost:B\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\n\
    T:Mode$ AttackerUnblocked | ValidCard$ Creature.EnchantedBy | Execute$ Quiet | OptionalDecider$ You | TriggerDescription$ You may do this. If you do, that player discards a card at random.\n\
    SVar:Quiet:DB$ Effect | RememberObjects$ TriggeredAttackerLKICopy | StaticAbilities$ Skip | ForgetOnMoved$ Battlefield | SubAbility$ Take\n\
    SVar:Skip:Mode$ AssignNoCombatDamage | ValidCard$ Card.IsRemembered\n\
    SVar:Take:DB$ Discard | Defined$ TriggeredDefendingPlayer | Mode$ Random | NumCards$ 1\nOracle:Enchant creature you control. You may have it assign no combat damage this turn. If you do, defending player discards a card at random.";
    for yes in [false, true] {
        let mut sc = game(3, aura);
        let cat = sc.card(A, Battlefield, "Test Crest");
        let bell = sc.card(A, Battlefield, "Test Bell");
        sc.attach(bell, cat);
        sc.card(B, Hand, "Forest");
        sc.card(C, Hand, "Forest");
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(bell)).join(" ");
        assert!(
            words.contains("you may have it assign no combat damage"),
            "{words}"
        );
        swing(&mut s);
        s.pass_all()
            .pick("choose", |_, o| matches!(o, OptionDesc::Accept) == yes);
        for _ in 0..16 {
            if s.st.turn.step == Step::PostcombatMain {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        assert_eq!(s.st.player(B).life, if yes { 40 } else { 37 });
        assert_eq!(s.st.zones.hands[B.index()].is_empty(), yes);
        assert_eq!(s.st.zones.hands[C.index()].len(), 1);
    }
}
