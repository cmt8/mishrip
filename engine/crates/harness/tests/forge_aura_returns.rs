//! D-170. CR 400.7f, 603.10a, 704.5m (2026-11-06).
//! Rules and links in docs/rules-notes/d170-aura-returns.md.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const AURA: &str = "Test Porcelain Nest";
const BIRD: &str = "Test Bunting";
const HOME: &str = "Destination$ Hand | Defined$ Self";
const AGAIN: &str = "Destination$ Battlefield | Defined$ Self.YouOwn";

fn nest(effect: &str) -> String {
    format!(
        "Name:{AURA}\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.EnchantedBy | Execute$ Return | TriggerDescription$ Text.\n\
        SVar:Return:DB$ ChangeZone | Origin$ Graveyard | {effect}\nOracle:Text."
    )
}

fn scene(aura: &str, other: &[&str]) -> (Scenario, ObjectId, ObjectId) {
    let mut cards = vec![
        aura,
        "Name:Test Bunting\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nOracle:",
        "Name:Test Gust\nManaCost:U\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
        "Name:Test Tide\nManaCost:U\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.",
    ];
    cards.extend_from_slice(other);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        170,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &["Island"; 4]);
    sc.cards(P, Zone::Hand, &["Test Gust", "Test Tide"]);
    let bird = sc.card(Q, Zone::Battlefield, BIRD);
    let aura = sc.card(P, Zone::Battlefield, AURA);
    sc.attach(aura, bird);
    sc.turn(P, Step::PrecombatMain);
    (sc, bird, aura)
}

fn kill_host(sc: Scenario, bird: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Gust").target_object(bird).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s
}

// D-1866. A trigger printed on the Aura belongs to its controller.
fn rescue(tapped: bool) -> String {
    let flag = if tapped { "Tapped$ True | " } else { "" };
    let text = if tapped { " tapped" } else { "" };
    nest(&format!("Destination$ Battlefield | {flag}Defined$ TriggeredNewCardLKICopy"))
        .replace("Oracle:Text.",&format!("Oracle:Enchant creature\\nWhen enchanted creature dies, return it to the battlefield{text} under its owner's control."))
}

#[test]
fn cr_603_3a_the_aura_controller_gets_the_trigger_and_the_owner_gets_the_card() {
    for (tapped, together) in [(true, false), (false, true)] {
        let (sc, bird, _) = scene(&rescue(tapped), &[]);
        let mut s = if together {
            let mut s = Script::new(sc.build());
            s.cast("Test Tide").pay().pass_all();
            s
        } else {
            kill_host(sc, bird)
        };
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, P);
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let returned = g.find(Q, Zone::Battlefield, BIRD).unwrap();
            assert_ne!(returned, bird);
            assert_eq!(chars(&g.st, returned).controller, Q);
            assert_eq!(g.st.object(returned).tapped, tapped);
            assert!(g.find(P, Zone::Graveyard, AURA).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn standalone_controller_overrides_stay_blocked_even_with_matching_oracle() {
    let aura = rescue(true).replace(
        "Execute$ Return",
        "Execute$ Return | TriggerController$ TriggeredCardController",
    );
    for bad in [
        aura.clone(),
        aura.replace("When enchanted", "Whenever enchanted"),
        aura.replace("Tapped$ True", "Tapped$ False"),
        aura.replace("owner's", "your"),
        aura.replace("TriggeredCardController", "You"),
        aura.replace(
            "Defined$ TriggeredNewCardLKICopy",
            "GainControl$ True | Defined$ TriggeredNewCardLKICopy",
        ),
        aura.replace("Execute$ Return", "OptionalDecider$ You | Execute$ Return"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_400_7f_uses_the_actual_aura_put_into_the_graveyard_by_state_based_actions() {
    let (mut sc, bird, _) = scene(&nest(HOME), &[]);
    let other = sc.card(P, Zone::Graveyard, AURA);
    let mut s = kill_host(sc, bird);
    assert!(s.find(Q, Zone::Graveyard, BIRD).is_some());
    assert!(s.find(P, Zone::Hand, AURA).is_none());
    s.pass_all();
    assert!(s.find(P, Zone::Hand, AURA).is_some());
    assert_eq!(s.find(P, Zone::Graveyard, AURA), Some(other));
}

#[test]
fn cr_603_10a_looks_back_at_the_attachment_when_both_leave_together() {
    let (sc, _, _) = scene(&nest(HOME), &[]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tide").pay().pass_all();
    assert!(s.find(P, Zone::Graveyard, AURA).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(P, Zone::Hand, AURA).is_some());
}

#[test]
fn cr_400_7f_separate_instructions_in_the_same_spell_are_not_simultaneous() {
    let sweep = "Name:Test Maelstrom\nManaCost:U\nTypes:Instant\n\
        A:SP$ DestroyAll | ValidCards$ Creature | SubAbility$ Rain | SpellDescription$ Text.\n\
        SVar:Rain:DB$ DestroyAll | ValidCards$ Enchantment\nOracle:Text.";
    let (mut sc, _, _) = scene(&nest(HOME), &[sweep]);
    sc.card(P, Zone::Hand, "Test Maelstrom");
    let mut s = Script::new(sc.build());
    s.cast("Test Maelstrom").pay().pass_all();
    let grave = s.find(P, Zone::Graveyard, AURA).unwrap();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.find(P, Zone::Graveyard, AURA), Some(grave));
}

#[test]
fn cr_400_7_a_later_zone_change_breaks_the_link_even_if_the_same_card_dies_again() {
    let raise = "Name:Test Rebuild\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Enchantment.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
    let fall = "Name:Test Disassemble\nManaCost:U\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
    let (mut sc, bird, _) = scene(&nest(HOME), &[raise, fall]);
    let new_host = sc.card(P, Zone::Battlefield, BIRD);
    sc.cards(P, Zone::Hand, &["Test Rebuild", "Test Disassemble"]);
    let mut s = kill_host(sc, bird);
    let grave = s.find(P, Zone::Graveyard, AURA).unwrap();
    s.cast("Test Rebuild").target_object(grave).pay().pass_all();
    if s.kind() == ChoiceKind::AuraHost {
        s.pick("my bird", |_, o| *o == OptionDesc::Card { card: new_host });
    }
    let returned = s.find(P, Zone::Battlefield, AURA).unwrap();
    s.cast("Test Disassemble")
        .target_object(returned)
        .pay()
        .pass_all();
    let again = s.find(P, Zone::Graveyard, AURA).unwrap();
    assert_ne!(grave, again);
    s.pass_all();
    assert_eq!(s.find(P, Zone::Graveyard, AURA), Some(again));
}

#[test]
fn cr_400_7f_aura_exiled_instead_does_not_return() {
    let replacement = "Name:Test Sieve\nManaCost:U\nTypes:Artifact\n\
        R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Enchantment | ReplaceWith$ Exile | Description$ Text.\n\
        SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
    let (mut sc, bird, _) = scene(&nest(HOME), &[replacement]);
    sc.card(P, Zone::Battlefield, "Test Sieve");
    let mut s = kill_host(sc, bird);
    s.pass_all();
    assert!(s.find(P, Zone::Exile, AURA).is_some());
}

#[test]
fn cr_303_4f_chooses_what_to_enchant_or_stays_in_the_graveyard() {
    let (mut sc, bird, _) = scene(&nest(AGAIN), &[]);
    let new_host = sc.card(P, Zone::Battlefield, BIRD);
    sc.card(Q, Zone::Battlefield, BIRD);
    let mut s = kill_host(sc, bird);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    assert_eq!(s.who(), P);
    s.pick("my bird", |_, o| *o == OptionDesc::Card { card: new_host });
    let id = s.find(P, Zone::Battlefield, AURA).unwrap();
    assert_eq!(s.st.object(id).attached_to, Some(new_host));

    let (sc, bird, _) = scene(&nest(AGAIN), &[]);
    let mut s = kill_host(sc, bird);
    s.pass_all();
    assert!(s.find(P, Zone::Graveyard, AURA).is_some());
}

#[test]
fn your_graveyard_is_distinct_from_its_owners_graveyard() {
    for (effect, zone) in [(AGAIN, Zone::Graveyard), (HOME, Zone::Hand)] {
        let (mut sc, bird, aura) = scene(&nest(effect), &[]);
        sc.card(P, Zone::Battlefield, BIRD);
        sc.st.objects.get_mut(&aura).unwrap().controller = Q;
        let mut s = kill_host(sc, bird);
        assert_eq!(s.st.stack.last().unwrap().controller, Q);
        s.pass_all();
        assert!(s.find(P, zone, AURA).is_some());
    }
}

#[test]
fn the_enchanted_permanents_last_controller_can_return_the_aura() {
    let aura =
        nest("Destination$ Battlefield | Defined$ Self | GainControl$ TriggeredCardController")
            .replace("Destination$ Graveyard", "Destination$ Any");
    let bounce = "Name:Test Return\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let (mut sc, bird, _) = scene(&aura, &[bounce]);
    sc.card(P, Zone::Hand, "Test Return");
    sc.st.objects.get_mut(&bird).unwrap().owner = P;
    let new_host = sc.card(Q, Zone::Battlefield, BIRD);
    sc.card(P, Zone::Battlefield, BIRD);
    let mut s = Script::new(sc.build());
    s.cast("Test Return")
        .target_object(bird)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(P, Zone::Hand, BIRD).is_some());
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    assert_eq!(s.who(), Q);
    s.pick("new host", |_, o| *o == OptionDesc::Card { card: new_host });
    let id = s.find(P, Zone::Battlefield, AURA).unwrap();
    assert_eq!(chars(&s.st, id).controller, Q);
    assert_eq!(s.st.object(id).attached_to, Some(new_host));
}

#[test]
fn cr_712_11a_two_independent_graveyard_objects_return_in_the_same_resolution() {
    let aura = nest(
        "Destination$ Battlefield | Defined$ TriggeredNewCardLKICopy | GainControl$ True | SubAbility$ Hatch\n\
        SVar:Hatch:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ Self | GainControl$ True | Transformed$ True\n\
        AlternateMode:DoubleFaced",
    ).replace("Oracle:Text.", "Oracle:Return that card to the battlefield under your control.") + "\n\nALTERNATE\n\nName:Test Hatchling\nManaCost:no cost\nColors:blue\nTypes:Creature Bird\nPT:2/3\nOracle:";
    let (sc, bird, _) = scene(&aura, &[]);
    let mut s = kill_host(sc, bird);
    s.pass_all();
    let hatchling = s.find(P, Zone::Battlefield, "Test Hatchling").unwrap();
    let bunting = s.find(Q, Zone::Battlefield, BIRD).unwrap();
    assert_eq!(chars(&s.st, hatchling).name, "Test Hatchling");
    assert_eq!(s.st.object(hatchling).attached_to, None);
    assert_eq!(chars(&s.st, bunting).controller, P);
}

#[test]
fn refuses_unrelated_events_equipment_and_unhandled_attachment_instructions() {
    let aura = nest(HOME);
    for blocked in [
        aura.replace("Card.EnchantedBy", "Creature"),
        aura.replace(
            "Enchantment Aura\nK:Enchant:Creature",
            "Artifact Equipment\nK:Equip:1",
        )
        .replace("Card.EnchantedBy", "Card.EquippedBy"),
        aura.replace("Defined$ Self", "Defined$ Self.OppOwn"),
        nest("Destination$ Battlefield | Defined$ Self | AttachedTo$ Creature.YouCtrl"),
        nest("Destination$ Battlefield | Defined$ Self | GainControl$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&blocked).is_empty(), "{blocked}");
    }
}

#[test]
fn cr_800_4b_no_default_to_owner_if_the_designated_controller_left() {
    use engine_core::actions::{GameAction, execute};
    let aura =
        nest("Destination$ Battlefield | Defined$ Self | GainControl$ TriggeredCardController");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                &aura,
                "Name:Test Bunting\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nOracle:",
                "Name:Test Gust\nManaCost:U\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        170,
    );
    for p in [P, Q, PlayerId(2)] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &["Island", BIRD]);
    sc.card(P, Zone::Hand, "Test Gust");
    let bird = sc.card(Q, Zone::Battlefield, BIRD);
    let aura = sc.card(P, Zone::Battlefield, AURA);
    sc.attach(aura, bird);
    sc.turn(P, Step::PrecombatMain);
    let mut s = kill_host(sc, bird);
    execute(
        &mut s.st,
        GameAction::LoseGame {
            player: Q,
            reason: engine_core::events::LossReason::ZeroLife,
        },
    );
    execute(&mut s.st, GameAction::LeaveGame { player: Q });
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.find(P, Zone::Graveyard, AURA).is_some());
}

#[test]
fn cr_602_2_a_graveyard_activation_pays_now_and_returns_only_the_original_card() {
    let stork = "Name:Test Stork\nManaCost:U\nTypes:Creature Bird\nPT:2/2\n\
        A:AB$ ChangeZone | Cost$ Sac<1/Artifact> | Origin$ Graveyard | Destination$ Battlefield | ActivationZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
    let food = "Name:Test Toast\nManaCost:1\nTypes:Artifact Food\nOracle:";
    let exile = "Name:Test Fade\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for respond in [false, true] {
        let (mut sc, _, _) = scene(&nest(HOME), &[stork, food, exile]);
        let payment = sc.card(P, Zone::Battlefield, "Test Toast");
        let card = sc.card(P, Zone::Graveyard, "Test Stork");
        sc.card(P, Zone::Hand, "Test Fade");
        let mut s = Script::new(sc.build());
        s.activate("Test Stork");
        s.pick("sacrifice the toast", |_, o| {
            *o == OptionDesc::Card { card: payment }
        });
        assert!(s.find(P, Zone::Graveyard, "Test Toast").is_some());
        assert!(s.st.objects.contains_key(&card));
        if respond {
            s.cast("Test Fade").target_object(card).pay().pass_all();
        }
        s.pass_all();
        let expected = if respond {
            Zone::Exile
        } else {
            Zone::Battlefield
        };
        assert!(s.find(P, expected, "Test Stork").is_some());
    }
}

#[test]
fn cr_400_7e_a_paid_dies_trigger_can_attach_to_the_newly_returned_permanent() {
    let mantle = "Name:Test Plumage\nManaCost:U\nTypes:Artifact Equipment\nK:Equip:1\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.!token+YouOwn | Execute$ TrigReturn | TriggerDescription$ Text.\n\
        SVar:TrigReturn:AB$ ChangeZone | Cost$ 1 | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Battlefield | RememberChanged$ True | SubAbility$ Attach\n\
        SVar:Attach:DB$ Attach | Defined$ Remembered | SubAbility$ Clear\n\
        SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    let (mut sc, _, _) = scene(&nest(HOME), &[mantle]);
    let source = sc.card(P, Zone::Battlefield, "Test Plumage");
    let bird = sc.card(P, Zone::Battlefield, BIRD);
    let mut s = kill_host(sc, bird);
    s.pass_all();
    s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
    let returned = s.find(P, Zone::Battlefield, BIRD).unwrap();
    assert_ne!(returned, bird);
    assert_eq!(s.st.object(source).attached_to, Some(returned));
}

// D-655. One death, two new objects and a delayed return.
const REJOIN: &str = "Destination$ Battlefield | Defined$ TriggeredNewCardLKICopy | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Wait\n\
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Rejoin | TriggerDescription$ Text. | SubAbility$ Clear | RememberObjects$ Remembered\n\
SVar:Rejoin:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ Self | AttachedTo$ DelayTriggerRememberedLKI\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True";

fn end_step(s: &mut Script) {
    for _ in 0..60 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::End => {
                assert_eq!(s.st.stack.len(), 1);
                return;
            }
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(engine_core::Response::Pick(vec![]))
            }
            other => panic!("unexpected decision {other:?}"),
        };
    }
    panic!("missing end step");
}

#[test]
fn the_trigger_links_the_original_aura_and_only_the_returned_creature_across_a_save() {
    for stolen in [false, true] {
        let (mut sc, bird, aura) = scene(&nest(REJOIN), &[]);
        let other = sc.card(P, Zone::Graveyard, AURA);
        let text = card_model::describe::rules_text(sc.st.card_def(aura)).join(" ");
        assert!(
            text.contains("under its owner's control")
                && text.contains("attached to that creature"),
            "{text}"
        );
        sc.card(P, Zone::Battlefield, BIRD);
        if stolen {
            sc.st.objects.get_mut(&aura).unwrap().controller = Q;
        }
        let mut s = kill_host(sc, bird);
        s.pass_all();
        let host = s.find(Q, Zone::Battlefield, BIRD).unwrap();
        assert_ne!(host, bird);
        assert_eq!(chars(&s.st, host).controller, Q);
        assert!(s.find(P, Zone::Battlefield, AURA).is_none());
        assert!(s.st.stack.is_empty());
        s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
        end_step(&mut s);
        let expected = if stolen { Q } else { P };
        assert_eq!(s.st.stack[0].controller, expected);
        s.pass_all();
        let returned = s.find(P, Zone::Battlefield, AURA).unwrap();
        assert_ne!(aura, returned);
        assert_eq!(s.st.object(returned).attached_to, Some(host));
        assert_eq!(chars(&s.st, returned).controller, expected);
        assert_eq!(s.find(P, Zone::Graveyard, AURA), Some(other));
        assert!(s.st.delayed.is_empty());
    }
}

#[test]
fn the_specified_host_must_still_be_the_returned_permanent_at_resolution() {
    let second = "Name:Test Second Spring\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let (mut sc, bird, _) = scene(&nest(REJOIN), &[second]);
    sc.card(P, Zone::Battlefield, BIRD);
    sc.cards(P, Zone::Hand, &["Test Gust", "Test Second Spring"]);
    let mut s = kill_host(sc, bird);
    s.pass_all();
    let host = s.find(Q, Zone::Battlefield, BIRD).unwrap();
    end_step(&mut s);
    s.cast("Test Gust").target_object(host).pay().pass_all();
    let new = s.find(Q, Zone::Graveyard, BIRD).unwrap();
    s.cast("Test Second Spring")
        .target_object(new)
        .pay()
        .pass_all();
    assert_ne!(s.find(Q, Zone::Battlefield, BIRD).unwrap(), host);
    s.pass_all();
    assert!(s.find(P, Zone::Graveyard, AURA).is_some());
    assert!(s.find(P, Zone::Battlefield, AURA).is_none());
}

#[test]
fn the_aura_stays_in_the_graveyard_when_the_host_is_no_longer_legal() {
    let (mut sc, bird, _) = scene(
        &nest(REJOIN).replace("K:Enchant:Creature", "K:Enchant:Creature.YouCtrl"),
        &[],
    );
    sc.st.objects.get_mut(&bird).unwrap().controller = P;
    sc.card(P, Zone::Battlefield, BIRD);
    let mut s = kill_host(sc, bird);
    s.pass_all();
    let host = s.find(Q, Zone::Battlefield, BIRD).unwrap();
    assert_eq!(chars(&s.st, host).controller, Q);
    end_step(&mut s);
    s.pass_all();
    assert!(s.find(P, Zone::Graveyard, AURA).is_some());
    assert!(s.find(P, Zone::Battlefield, AURA).is_none());
}

#[test]
fn reject_a_different_host_delay_or_caster_in_a_delayed_aura_return() {
    for bad in [
        REJOIN.replace(
            "AttachedTo$ DelayTriggerRememberedLKI",
            "AttachedTo$ Creature.YouCtrl",
        ),
        REJOIN.replace("Phase$ End of Turn", "Phase$ Upkeep"),
        REJOIN.replace("Defined$ Self", "Defined$ Self.YouOwn"),
        REJOIN.replace("RememberChanged$ True", "RememberChanged$ False"),
        REJOIN.replace(
            "DB$ DelayedTrigger",
            "DB$ DelayedTrigger | ValidPlayer$ You",
        ),
    ] {
        assert!(!forge_test_blockers(&nest(&bad)).is_empty(), "{bad}");
    }
}
