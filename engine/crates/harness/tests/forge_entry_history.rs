//! D-147. Conditions checked on entry, docs/rules-notes/d147-entry.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{Event, GameConfig, PlayerId, Primitive, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const CRAB: &str =
    "Name:Test Brass Crab\nManaCost:U\nTypes:Legendary Artifact Creature Crab\nPT:1/2\nOracle:";
const TIDE: &str = "Name:Test Black Tide\nManaCost:U\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Falling Mist\nManaCost:U\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![CRAB, TIDE, MIST];
    cards.extend_from_slice(extra);
    let tokens = [(
        "u_1_1_test_fish",
        "Name:Test Silverfin Token\nManaCost:no cost\nTypes:Creature Fish\nPT:1/1\nOracle:Text.",
    )];
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &tokens),
        147,
    );
    for player in [P, Q, R] {
        sc.library(player, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &["Island"; 5]);
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn fish(test: &str, vars: &str) -> String {
    format!(
        "Name:Test Shoal Leader\nManaCost:U\nTypes:Legendary Creature Fish\nPT:4/4\nK:etbCounter:P1P1:2:{test}:Text.\n{vars}\nOracle:Text."
    )
}
fn lens(test: &str) -> String {
    format!(
        "Name:Test Reading Lens\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count${test}\nOracle:Text."
    )
}
fn check(s: &Script, yes: bool) {
    let id = s.find(P, Zone::Battlefield, "Test Shoal Leader").unwrap();
    assert_eq!(
        s.st.object(id).counters_of(CounterKind::PlusOne),
        if yes { 2 } else { 0 }
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::Replaced { .. })),
        usize::from(yes)
    );
}

#[test]
fn cr_614_12_presence_counts_before_entry() {
    for condition in ["IsPresent$ Creature.YouCtrl+powerGE4", "CheckSVar$ Ready"] {
        let vars = if condition.starts_with("Check") {
            "SVar:Ready:Count$Valid Creature.YouCtrl+powerGE4"
        } else {
            ""
        };
        let leader = fish(condition, vars);
        let whale = "Name:Test Humpback\nManaCost:4 U\nTypes:Creature Whale\nPT:5/5\nOracle:";
        for controller in [None, Some(P), Some(Q)] {
            let mut sc = scene(&[&leader, whale]);
            sc.card(P, Zone::Hand, "Test Shoal Leader");
            if let Some(p) = controller {
                sc.card(p, Zone::Battlefield, "Test Humpback");
            }
            let mut s = Script::new(sc.build());
            s.cast("Test Shoal Leader").pay().pass_all();
            check(&s, controller == Some(P));
        }
    }
}

#[test]
fn cr_400_7d_cast_from_hand_compared_with_command_zone_and_reanimation() {
    let leader = fish(
        "CheckSVar$ FromHand",
        "SVar:FromHand:Count$wasCastFromYourHandByYou.1.0",
    );
    let raise = "Name:Test New Spring\nManaCost:U\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
    for zone in [Zone::Hand, Zone::Command, Zone::Graveyard] {
        let mut sc = scene(&[&leader, raise]);
        sc.card(P, Zone::Hand, "Test New Spring");
        if zone == Zone::Command {
            sc.commander(P, zone, "Test Shoal Leader");
        } else {
            sc.card(P, zone, "Test Shoal Leader");
        }
        let mut s = Script::new(sc.build());
        if zone == Zone::Graveyard {
            s.cast("Test New Spring").target("Test Shoal Leader");
        } else {
            s.cast("Test Shoal Leader");
        }
        s.pay().pass_all();
        check(&s, zone == Zone::Hand);
    }
}

#[test]
fn converge_checks_the_payment_on_the_entering_spell() {
    for (price, paid) in [("U", true), ("0", false)] {
        let leader = fish("CheckSVar$ X", "SVar:X:Count$Converge")
            .replace("ManaCost:U", &format!("ManaCost:{price}"));
        let mut sc = scene(&[&leader]);
        sc.card(P, Zone::Hand, "Test Shoal Leader");
        let mut s = Script::new(sc.build());
        s.cast("Test Shoal Leader").pay().pass_all();
        check(&s, paid);
    }
}

#[test]
fn cr_614_12_morbid_uses_the_tokens_death() {
    let leader = fish("CheckSVar$ Count$Morbid.1.0", "");
    let swarm = "Name:Test Float\nManaCost:U\nTypes:Sorcery\nA:SP$ Token | TokenScript$ u_1_1_test_fish | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[&leader, swarm]);
    sc.cards(
        P,
        Zone::Hand,
        &["Test Float", "Test Black Tide", "Test Shoal Leader"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Float").pay().pass_all();
    s.cast("Test Black Tide").pay().pass_all();
    assert!(s.st.player(P).permanent_left_this_turn);
    s.cast("Test Shoal Leader").pay().pass_all();
    check(&s, true);
}

#[test]
fn cr_603_10a_revolt_uses_the_last_controller() {
    for (test, vars) in [
        ("Revolt$ True", ""),
        ("CheckSVar$ Ready", "SVar:Ready:Count$Revolt.1.0"),
    ] {
        let leader = fish(test, vars);
        for (owner, controller) in [(Q, P), (P, Q)] {
            let mut sc = scene(&[&leader]);
            let crab = sc.card(owner, Zone::Battlefield, "Test Brass Crab");
            sc.cards(P, Zone::Hand, &["Test Falling Mist", "Test Shoal Leader"]);
            let mut st = sc.build();
            st.objects.get_mut(&crab).unwrap().controller = controller;
            st.generation += 1;
            let mut s = Script::new(st);
            assert!(!s.st.player(P).permanent_left_this_turn);
            s.cast("Test Falling Mist")
                .target_object(crab)
                .pay()
                .pass_all();
            assert!(s.st.player(controller).permanent_left_this_turn);
            assert!(!s.st.player(owner).permanent_left_this_turn);
            assert!(player_view(&s.st, R).players[controller.index()].permanent_left_this_turn);
            s.cast("Test Shoal Leader").pay().pass_all();
            check(&s, controller == P);
        }
    }
}

#[test]
fn cr_800_4a_permanent_leaving_with_its_owner() {
    let hit = "Name:Test Undertow\nManaCost:U\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[hit]);
    let crab = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
    sc.life(Q, 1);
    sc.card(P, Zone::Hand, "Test Undertow");
    let mut st = sc.build();
    st.objects.get_mut(&crab).unwrap().controller = P;
    st.generation += 1;
    let mut s = Script::new(st);
    s.cast("Test Undertow").target_player(Q).pay().pass_all();
    assert!(s.st.player(Q).has_lost);
    assert!(s.st.player(P).permanent_left_this_turn);
    assert!(!s.st.player(R).permanent_left_this_turn);
}

#[test]
fn cr_603_4_revolt_as_trigger_and_resolution_condition() {
    let watcher = "Name:Test Lookout\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
      T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Revolt$ True | Execute$ Gift | TriggerDescription$ Text.\n\
      SVar:Gift:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    let boon = "Name:Test Deep Spring\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | Condition$ Revolt | SpellDescription$ Text.\nOracle:Text.";
    for yes in [false, true] {
        let mut sc = scene(&[watcher, boon]);
        sc.card(P, Zone::Battlefield, "Test Brass Crab");
        sc.cards(
            P,
            Zone::Hand,
            &["Test Falling Mist", "Test Lookout", "Test Deep Spring"],
        );
        let mut s = Script::new(sc.build());
        if yes {
            s.cast("Test Falling Mist")
                .target("Test Brass Crab")
                .pay()
                .pass_all();
        }
        s.cast("Test Lookout").pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(yes));
        if yes {
            s.pass_all();
        }
        s.cast("Test Deep Spring").pay().pass_all();
        assert_eq!(s.st.player(P).life, if yes { 45 } else { 40 });
    }
}

#[test]
fn cr_601_2i_include_the_entering_spell_itself() {
    let leader = fish(
        "CheckSVar$ Ready",
        "SVar:Ready:Count$Compare N GE2.1.0\nSVar:N:Count$ThisTurnCast_Card.YouCtrl",
    );
    for yes in [false, true] {
        let mut sc = scene(&[&leader]);
        sc.cards(P, Zone::Hand, &["Test Black Tide", "Test Shoal Leader"]);
        let mut s = Script::new(sc.build());
        if yes {
            s.cast("Test Black Tide").pay().pass_all();
        }
        s.cast("Test Shoal Leader").pay().pass_all();
        check(&s, yes);
    }
}

#[test]
fn cr_608_2i_count_cast_spells_once_with_their_earlier_types() {
    for (filter, n) in [
        ("Card.YouCtrl", 3),
        ("Card.nonCreature+YouCtrl", 2),
        ("Card.Blue+YouCtrl", 3),
        ("Card.OppCtrl", 0),
        ("Creature.YouCtrl,Artifact.YouCtrl", 1),
        ("Instant.YouCtrl,Sorcery.YouCtrl", 2),
        ("Card.YouCtrl$CardTypes", 4),
        ("Card.wasCastFromYourHandByYou", 2),
    ] {
        let tally = lens(&format!("ThisTurnCast_{filter}"));
        let mut sc = scene(&[&tally]);
        sc.commander(P, Zone::Command, "Test Brass Crab");
        sc.cards(P, Zone::Hand, &["Test Black Tide", "Test Reading Lens"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Brass Crab").pay().pass_all();
        s.cast("Test Black Tide").pay().pass_all();
        s.pick("decline command zone", |_, o| {
            matches!(o, engine_core::OptionDesc::Decline)
        });
        s.cast("Test Reading Lens").pay().pass_all();
        assert_eq!(s.st.player(P).life, 40 + n, "{filter}");
    }
}

#[test]
fn cr_500_1_history_resets_when_the_turn_ends() {
    let mut sc = scene(&[]);
    sc.card(P, Zone::Battlefield, "Test Brass Crab");
    sc.card(P, Zone::Hand, "Test Black Tide");
    let mut s = Script::new(sc.build());
    s.cast("Test Black Tide").pay().pass_all();
    assert!(s.st.player(P).permanent_left_this_turn);
    assert_eq!(s.st.player(P).cast_this_turn.len(), 1);
    for _ in 0..200 {
        if s.st.turn.active == Q {
            break;
        }
        let response = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(response);
    }
    assert_eq!(s.st.turn.active, Q);
    assert!(!s.st.player(P).permanent_left_this_turn);
    assert!(s.st.player(P).cast_this_turn.is_empty());
}

#[test]
fn refuse_unavailable_context_and_distinct_qualifications() {
    for clause in [
        "CheckSVar$ Missing",
        "CheckSVar$ FromHand | SVarCompare$ EQ0",
        "Revolt$ False",
        "IsPresent$ Creature.YouCtrl | PresentCompare$ GE2",
        "Adamant$ White",
    ] {
        let c = fish(clause, "SVar:FromHand:Count$wasCastFromYourHandByYou.1.0");
        assert!(
            forge_test_blockers(&c)
                .iter()
                .any(|b| b == "kw:etbCounter-condition"),
            "{clause}"
        );
    }
    for expr in ["Count$CardPower", "Count$xPaid", "Count$ConvergeX"] {
        let c = fish("CheckSVar$ X", &format!("SVar:X:{expr}"));
        assert!(!forge_test_blockers(&c).is_empty(), "{expr}");
    }
    for filter in [
        "Card.!CastSaSource",
        "Card.cmcLE2+YouCtrl",
        "Card.YouCtrl+OppCtrl",
        "Instant.YouCtrl,Sorcery.OppCtrl",
        "Card.Self",
        "Permanent.YouCtrl",
        "Card.YouCtrl$Names",
        "Card.YouCtrl,",
    ] {
        assert!(
            !forge_test_blockers(&lens(&format!("ThisTurnCast_{filter}"))).is_empty(),
            "{filter}"
        );
    }
}

#[test]
fn cr_602_5_inline_activation_and_static_test_change_on_cast() {
    let gate = "Name:Test Iron Gate\nManaCost:U\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ T | LifeAmount$ 1 | CheckSVar$ Count$ThisTurnCast_Card.YouCtrl | SVarCompare$ GE1 | SpellDescription$ Text.\nOracle:Text.";
    let eel = "Name:Test Glow Eel\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        S:Mode$ Continuous | AffectedDefined$ Self | CheckSVar$ X | SVarCompare$ GE1 | AddPower$ 2 | Description$ Text.\n\
        SVar:X:Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl\nOracle:Text.";
    let mut sc = scene(&[gate, eel]);
    let id = sc.card(P, Zone::Battlefield, "Test Iron Gate");
    let fish = sc.card(P, Zone::Battlefield, "Test Glow Eel");
    sc.card(P, Zone::Hand, "Test Black Tide");
    let mut s = Script::new(sc.build());
    let enabled = |s: &Script| {
        s.has(|_,o|matches!(o,engine_core::OptionDesc::ActivateAbility { source,.. } if *source==id))
    };
    assert!(!enabled(&s));
    assert_eq!(engine_core::layers::chars(&s.st, fish).power, Some(1));
    s.cast("Test Black Tide").pay();
    assert!(enabled(&s));
    assert_eq!(engine_core::layers::chars(&s.st, fish).power, Some(3));
    s.activate("Test Iron Gate").pass_all();
    assert_eq!(s.st.player(P).life, 41);
}

#[test]
fn cr_608_2i_cast_trigger_counts_other_spells_cast_before_it_resolves() {
    let gate = "Name:Test Blue Gate\nManaCost:U\nTypes:Artifact\n\
        T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Gift | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$ThisTurnCast_Card.YouCtrl\nOracle:Text.";
    let tap = "Name:Test Ripples\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[gate, tap]);
    sc.card(P, Zone::Battlefield, "Test Blue Gate");
    sc.cards(P, Zone::Hand, &["Test Black Tide", "Test Ripples"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Black Tide").pay().cast("Test Ripples").pay();
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(P).life, 45);
}

#[test]
fn cr_707_10_spell_copies_dont_count_as_cast() {
    let storm =
        lens("ThisTurnCast_Card.YouCtrl").replace("Types:Instant", "Types:Instant\nK:Storm");
    let mut sc = scene(&[&storm]);
    sc.cards(P, Zone::Hand, &["Test Black Tide", "Test Reading Lens"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Black Tide").pay().pass_all();
    s.cast("Test Reading Lens").pay().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P).life, 44);
    assert_eq!(s.st.player(P).cast_this_turn.len(), 2);
}

#[test]
fn cr_603_10a_simultaneous_departures_keep_control_before_aura_left() {
    let takeover = "Name:Test Shoal Song\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
        S:Mode$ Continuous | AffectedDefined$ Enchanted | GainControl$ You | Description$ Text.\nOracle:Text.";
    let sweep = TIDE
        .replace("ValidCards$ Creature", "ValidCards$ Permanent.nonLand")
        .replace("Test Black Tide", "Test Ocean Floor");
    let mut sc = scene(&[takeover, &sweep]);
    // The Aura is first in battlefield order. Visiting the Crab
    // only after removing the Aura would incorrectly credit Q too.
    let aura = sc.card(P, Zone::Battlefield, "Test Shoal Song");
    let crab = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
    sc.attach(aura, crab);
    sc.card(P, Zone::Hand, "Test Ocean Floor");
    let mut s = Script::new(sc.build());
    assert_eq!(engine_core::layers::controller_of(&s.st, crab), P);
    s.cast("Test Ocean Floor").pay().pass_all();
    assert!(s.st.player(P).permanent_left_this_turn);
    assert!(!s.st.player(Q).permanent_left_this_turn);
    assert_eq!(
        s.st.zone_entries
            .iter()
            .find(|entry| entry.old == Some(crab))
            .unwrap()
            .lki
            .controller,
        P
    );
}
