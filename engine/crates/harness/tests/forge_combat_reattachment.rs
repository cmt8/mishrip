//! D-2200. See docs/rules-notes/d2200-combat-reattachment.md.
use card_model::{AddedPhase, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCARF: &str = "Name:Test Relay Scarf
ManaCost:R
Types:Enchantment Aura
K:Enchant:Creature.YouCtrl:creature you control
T:Mode$ DamageDone | CombatDamage$ True | ValidTarget$ Player | ValidSource$ Card.AttachedBy | TriggerZones$ Battlefield | Execute$ Leave
SVar:Leave:DB$ SacrificeAll | ValidCards$ Card.EnchantedBy | SubAbility$ Move
SVar:Move:DB$ Attach | Object$ Self | Choices$ Creature.YouCtrl | ChoiceTitle$ Host | RememberAttached$ True | SubAbility$ Ready
SVar:Ready:DB$ UntapAll | ValidCards$ Creature.YouCtrl | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Repeat
SVar:Repeat:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const RUNNER: &str = "Name:Test Relay Runner\nManaCost:1\nTypes:Creature Scout\nPT:2/2\nOracle:";
const SAFE: &str = "Name:Test Relay Shield\nManaCost:1\nTypes:Creature Scout\nPT:2/2\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Relay Ward\nManaCost:1\nTypes:Creature Scout\nPT:2/2\nK:Protection from red\nOracle:Text.";
const SHY: &str =
    "Name:Test Relay Shy\nManaCost:1\nTypes:Creature Scout\nPT:2/2\nK:Shroud\nOracle:Text.";
const CUT: &str = "Name:Test Relay Snip\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";

fn hit(host: &str, others: &[&str]) -> (Script, ObjectId, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCARF, RUNNER, SAFE, WARD, SHY, CUT], &[]),
        2200,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let dealer = sc.card(A, Battlefield, host);
    let aura = sc.card(A, Battlefield, "Test Relay Scarf");
    sc.attach(aura, dealer);
    sc.card(A, Hand, "Test Relay Snip");
    let rest = sc.cards(A, Battlefield, others);
    let enemy = sc.card(B, Battlefield, "Test Relay Runner");
    for &id in rest.iter().chain([&enemy]) {
        sc.tapped(id);
    }
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: dealer,
                defender: B,
            }
        })
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 38);
    (s, aura, dealer, rest)
}

#[test]
fn cr_701_3_legal_hosts_after_sacrifice_then_another_combat() {
    let (mut s, aura, dealer, rest) = hit(
        "Test Relay Runner",
        &["Test Relay Shy", "Test Relay Ward", "Test Relay Runner"],
    );
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("attach this Aura to a creature you control")
            && text.contains("additional combat"),
        "{text}"
    );
    s.pass_all();
    assert!(!s.st.still_there(dealer));
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    assert_eq!(s.who(), A);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: rest[0] },
            OptionDesc::Card { card: rest[2] }
        ]
    );
    assert!(rest.iter().all(|&id| s.st.object(id).tapped));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.object(aura).attached_to, Some(rest[0]));
        assert!(rest.iter().all(|&id| !g.st.object(id).tapped));
        let enemy = g.find(B, Battlefield, "Test Relay Runner").unwrap();
        assert!(g.st.object(enemy).tapped);
        let pending = player_view(&g.st, B).phases.pending;
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].phase, AddedPhase::Combat);
        g.pass_all().pass_all();
        assert_eq!(g.st.turn.step, Step::BeginningOfCombat);
    }
    assert_eq!(&s.events[n..], replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cr_704_5m_no_legal_host_leaves_the_sacrifice_in_place_but_no_bonus() {
    let (mut s, aura, dealer, rest) = hit("Test Relay Runner", &["Test Relay Ward"]);
    s.pass_all();
    assert!(!s.st.still_there(dealer));
    assert!(!s.st.still_there(aura));
    assert!(s.find(A, Graveyard, "Test Relay Scarf").is_some());
    assert!(s.st.object(rest[0]).tapped);
    assert!(player_view(&s.st, A).phases.pending.is_empty());
}

#[test]
fn cr_118_12_a_prohibited_sacrifice_cannot_start_payment() {
    let (mut s, aura, dealer, rest) = hit("Test Relay Shield", &["Test Relay Runner"]);
    s.pass_all();
    assert_eq!(s.st.object(aura).attached_to, Some(dealer));
    assert!(s.st.object(rest[0]).tapped);
    assert!(player_view(&s.st, A).phases.pending.is_empty());
}

#[test]
fn cr_113_7a_the_damage_dealer_remains_identified_if_the_aura_leaves() {
    let (mut s, aura, dealer, rest) = hit("Test Relay Runner", &["Test Relay Runner"]);
    s.cast("Test Relay Snip")
        .target_object(aura)
        .pay()
        .pass_all();
    assert!(!s.st.still_there(aura));
    assert!(s.st.still_there(dealer));
    s.pass_all();
    assert!(!s.st.still_there(dealer));
    assert!(s.st.object(rest[0]).tapped);
    assert!(player_view(&s.st, A).phases.pending.is_empty());
}

#[test]
fn reject_different_subjects_unconditional_rewards_or_another_chooser() {
    for bad in [
        SCARF.replace("Card.AttachedBy", "Creature.YouCtrl"),
        SCARF.replace("CombatDamage$ True", "CombatDamage$ False"),
        SCARF.replace("Object$ Self", "Object$ Self | Chooser$ Opponent"),
        SCARF.replace("Choices$ Creature.YouCtrl", "Choices$ Creature"),
        SCARF.replacen(
            "ConditionDefined$ Remembered | ConditionPresent$ Card | ",
            "",
            1,
        ),
        SCARF.replace("AfterPhase$ EndCombat", "AfterPhase$ Main2"),
        SCARF.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
