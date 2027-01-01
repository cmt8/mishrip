//! D-145. Invented scripts and games. Rules in docs/rules-notes/d145-tap-or-untap.md.
use card_model::Keyword;
use card_model::describe::rules_text;
use engine_core::client::Seat;
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::view::seat_view;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:1\nTypes:{types}\n{body}\nOracle:Text.")
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        145,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 5]);
    sc
}

fn change(s: &mut Script, id: ObjectId, untap: bool, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::TapOrUntap { object: id, untap });
    assert_eq!(s.st.object(id).tapped, untap);
    let choice = if yes {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("change", |_, o| *o == choice);
    assert_eq!(s.st.object(id).tapped, untap != yes);
}

// CR 608.2b–d, 701.26a–b. A response changes what the decision can
// offer. A declined instruction doesn't stop an independent draw.
#[test]
fn choose_once_as_it_resolves_and_draw_either_way() {
    let trick = card(
        "Test Switch",
        "Instant",
        "A:SP$ TapOrUntap | ValidTgts$ Creature | SubAbility$ Draw | SpellDescription$ Text.\n\
        SVar:Draw:DB$ Draw | NumCards$ 1",
    );
    let tap = card(
        "Test Drowse",
        "Instant",
        "A:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    for (tap_first, yes) in [(true, false), (true, true), (false, true), (false, false)] {
        let mut sc = scenario(&[&trick, &tap]);
        let id = sc.card(P1, Zone::Battlefield, "Test Golem");
        let spell = sc.card(P0, Zone::Hand, "Test Switch");
        sc.card(P0, Zone::Hand, "Test Drowse");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(spell))
                .join(" ")
                .to_lowercase()
                .contains("may tap or untap target creature")
        );
        s.cast("Test Switch").target_object(id).pay();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if tap_first {
            s.cast("Test Drowse").target_object(id).pay().pass_all();
        }
        s.pass_all();
        let view = player_view(&s.st, P0);
        let guest = seat_view(&s.st, Seat::Spectator);
        assert!(guest.decision.is_none());
        assert_eq!(guest.waiting, Some((P0, s.kind())));
        let mut agent = ai::HeuristicAgent::new(1, s.st.catalog.clone());
        assert_eq!(
            agent.decide(&view, s.decision()),
            Response::Pick(vec![usize::from(tap_first)])
        );
        let hash = s.st.state_hash();
        for invalid in [vec![], vec![0, 1], vec![2]] {
            assert!(step(&mut s.st, Response::Pick(invalid)).is_err());
            assert_eq!(s.st.state_hash(), hash);
        }
        let mut copy = load_json(&save_json(&s.st)).unwrap();
        let answer = Response::Pick(vec![usize::from(!yes)]);
        let expected = step(&mut copy, answer).unwrap();
        let start = s.events.len();
        change(&mut s, id, tap_first, yes);
        assert_eq!(expected.truth, s.events[start..]);
        assert_eq!(copy.state_hash(), s.st.state_hash());
        assert!(s.find(P0, Zone::Hand, "Forest").is_some());
        assert_eq!(s.count(|e| matches!(e, Event::MayChosen { .. })), 1);
    }
}

// CR 603.5. A trigger still has a target before the player may decline.
// Forge's OptionalDecider must not introduce a second question.
#[test]
fn a_may_trigger_asks_just_once_after_targeting() {
    let c = card(
        "Test Bell",
        "Artifact",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Change | OptionalDecider$ You | TriggerDescription$ Text.\n\
        SVar:Change:DB$ TapOrUntap | ValidTgts$ Creature",
    );
    let mut sc = scenario(&[&c]);
    let host = sc.card(P0, Zone::Battlefield, "Test Golem");
    sc.tapped(host);
    sc.card(P0, Zone::Hand, "Test Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Bell")
        .pay()
        .pass_all()
        .target_object(host)
        .pass_all();
    change(&mut s, host, true, true);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::MayChosen { .. })), 1);
}

// CR 115.3, 608.2b. Distinct targets, two independent instructions.
// An illegal target cannot be changed or prompt the controller.
#[test]
fn two_permanents_in_order_or_just_the_remaining_one() {
    let c = card(
        "Test Switch",
        "Instant",
        "A:SP$ TapOrUntap | ValidTgts$ Permanent | SubAbility$ Next | SpellDescription$ Text.\n\
        SVar:Next:DB$ TapOrUntap | ValidTgts$ Permanent | TargetUnique$ True",
    );
    let rip = card(
        "Test Rip",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    for removed in [false, true] {
        let mut sc = scenario(&[&c, &rip]);
        let a = sc.card(P1, Zone::Battlefield, "Test Golem");
        let b = sc.card(P0, Zone::Battlefield, "Test Golem");
        sc.tapped(b);
        sc.cards(P0, Zone::Hand, &["Test Switch", "Test Rip"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Switch").target_object(a);
        assert!(!s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(a)
            }));
        s.target_object(b).pay();
        if removed {
            s.cast("Test Rip").target_object(a).pay().pass_all();
        }
        s.pass_all();
        if !removed {
            change(&mut s, a, false, false);
        }
        change(&mut s, b, true, true);
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

// CR 301.5f, 303.4m. Test the actual host, even if it's the
// opponent's. The same permanent relationship gates the activation.
#[test]
fn toggle_the_host_and_recheck_the_static_condition() {
    let e = card(
        "Test Chain",
        "Artifact Equipment",
        "A:AB$ TapOrUntap | Cost$ 1 | Defined$ Equipped | IsPresent$ Card.EquippedBy | SpellDescription$ Text.\n\
         S:Mode$ Continuous | AffectedDefined$ Equipped | AddPower$ 2 | IsPresent$ Card.EquippedBy+tapped | Description$ Text.",
    );
    let a = card(
        "Test Silk",
        "Enchantment Aura",
        "K:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddToughness$ 1 | IsPresent$ Creature.EnchantedBy+untapped | Description$ Text.",
    );
    let mut sc = scenario(&[&e, &a]);
    let host = sc.card(P1, Zone::Battlefield, "Test Golem");
    let chain = sc.card(P0, Zone::Battlefield, "Test Chain");
    let empty = sc.card(P0, Zone::Battlefield, "Test Chain");
    let silk = sc.card(P0, Zone::Battlefield, "Test Silk");
    sc.attach(chain, host);
    sc.attach(silk, host);
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==empty)));
    assert_eq!(chars(&s.st, host).toughness, Some(4));
    s.activate("Test Chain").pay().pass_all();
    change(&mut s, host, false, true);
    assert_eq!(chars(&s.st, host).power, Some(4));
    assert_eq!(chars(&s.st, host).toughness, Some(3));
}

#[test]
fn mandatory_toggle_has_no_prompt() {
    let c = card(
        "Test Switch",
        "Instant",
        "A:SP$ TapOrUntap | ValidTgts$ Creature | Toggle$ True | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&c]);
    let id = sc.card(P1, Zone::Battlefield, "Test Golem");
    sc.cards(P0, Zone::Hand, &["Test Switch"; 2]);
    let mut s = Script::new(sc.build());
    for tapped in [true, false] {
        s.cast("Test Switch").target_object(id).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(id).tapped, tapped);
    }
}

fn cleanup(s: &mut Script) {
    for _ in 0..50 {
        if s.st.turn.active == P1 {
            return;
        }
        s.pass();
    }
    panic!("did not reach cleanup")
}

// CR 611.2a,c, 613.1f, 613.7. A later grant can give a keyword
// back. Both temporary changes end at cleanup, indefinite loss persists.
#[test]
fn keyword_loss_obeys_timestamp_and_duration() {
    let unit = card(
        "Test Drake",
        "Creature Drake",
        "PT:3/3\nK:Flying\nK:Trample",
    );
    let loss = card(
        "Test Downdraft",
        "Instant",
        "A:SP$ Debuff | ValidTgts$ Creature | Keywords$ Flying & Trample | SpellDescription$ Text.",
    );
    let gain = card(
        "Test Wings",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | KW$ Flying | SpellDescription$ Text.",
    );
    let permanent = card(
        "Test Ground",
        "Instant",
        "A:SP$ Debuff | ValidTgts$ Creature | Keywords$ Trample | Duration$ Permanent | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&unit, &loss, &gain, &permanent]);
    sc.turn(P0, Step::PostcombatMain);
    let id = sc.card(P0, Zone::Battlefield, "Test Drake");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Downdraft", "Test Wings", "Test Ground"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Downdraft").target_object(id).pay().pass_all();
    assert!(!chars(&s.st, id).has(Keyword::Flying));
    assert!(!chars(&s.st, id).has(Keyword::Trample));
    s.cast("Test Wings").target_object(id).pay().pass_all();
    assert!(chars(&s.st, id).has(Keyword::Flying));
    s.cast("Test Ground").target_object(id).pay().pass_all();
    cleanup(&mut s);
    assert!(chars(&s.st, id).has(Keyword::Flying));
    assert!(!chars(&s.st, id).has(Keyword::Trample));
}

// CR 608.2c, 704.4. The creature with lethal damage loses
// indestructible before state-based actions next run.
#[test]
fn damage_then_remove_indestructible_from_the_same_target() {
    let unit = card("Test Rock", "Creature Golem", "PT:3/3\nK:Indestructible");
    let hit = card(
        "Test Break",
        "Instant",
        "A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 3 | SubAbility$ Lose | SpellDescription$ Text.\n\
        SVar:Lose:DB$ Debuff | Defined$ Targeted | Keywords$ Indestructible",
    );
    let mut sc = scenario(&[&unit, &hit]);
    let id = sc.card(P1, Zone::Battlefield, "Test Rock");
    sc.card(P0, Zone::Hand, "Test Break");
    let mut s = Script::new(sc.build());
    s.cast("Test Break").target_object(id).pay().pass_all();
    assert!(s.find(P1, Zone::Graveyard, "Test Rock").is_some());
}

// CR 702.14, 613.1f. All types of landwalk are removed, other
// abilities remain. Temporary loss ends at cleanup.
#[test]
fn remove_all_landwalk_only() {
    let unit = card(
        "Test Walker",
        "Creature Scout",
        "PT:2/2\nK:Landwalk:Forest\nK:Landwalk:Island\nK:Reach",
    );
    let loss = card(
        "Test Net",
        "Sorcery",
        "A:SP$ Debuff | ValidTgts$ Creature | AllSuffixKeywords$ walk | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&unit, &loss]);
    sc.turn(P0, Step::PostcombatMain);
    let id = sc.card(P0, Zone::Battlefield, "Test Walker");
    sc.card(P0, Zone::Hand, "Test Net");
    let mut s = Script::new(sc.build());
    let walks = |s: &Script| {
        chars(&s.st, id)
            .keywords
            .iter()
            .filter(|k| matches!(k, Keyword::Landwalk(_)))
            .count()
    };
    assert_eq!(walks(&s), 2);
    s.cast("Test Net").target_object(id).pay().pass_all();
    assert_eq!(walks(&s), 0);
    assert!(chars(&s.st, id).has(Keyword::Reach));
    cleanup(&mut s);
    assert_eq!(walks(&s), 2);
}

#[test]
fn unsupported_filters_keywords_and_durations_are_blocked() {
    for api in [
        "TapOrUntap | ValidTgts$ Player",
        "TapOrUntap | ValidTgts$ Creature | Toggle$ False",
        "TapOrUntap | ValidTgts$ Creature | Tapper$ Opponent",
        "TapOrUntap | ValidTgts$ Creature | TargetUnique$ True",
        "TapOrUntap | ValidTgts$ Creature | Defined$ Targeted",
        "TapOrUntap | ValidTgts$ Creature | TargetMax$ 2",
        "TapOrUntap | Defined$ Self",
        "Debuff | ValidTgts$ Player | Keywords$ Flying",
        "Debuff | ValidTgts$ Creature | Keywords$ Flying & NotAKeyword",
        "Debuff | ValidTgts$ Creature | Keywords$ Flying | AllSuffixKeywords$ walk",
        "Debuff | ValidTgts$ Creature | Duration$ UntilEndOfCombat | Keywords$ Flying",
        "Debuff | ValidTgts$ Creature | AllSuffixKeywords$ ward",
        "Debuff | ValidTgts$ Creature",
    ] {
        let c = card(
            "Test Invalid",
            "Instant",
            &format!("A:SP$ {api} | SpellDescription$ Text."),
        );
        assert!(!forge_test_blockers(&c).is_empty(), "{api}");
    }
    for host in ["Card.EnchantedBy", "Card.EquippedByTargeted"] {
        let c = card(
            "Test Invalid",
            "Artifact Equipment",
            &format!(
                "A:AB$ TapOrUntap | Cost$ 1 | Defined$ Equipped | IsPresent$ {host} | SpellDescription$ Text."
            ),
        );
        assert!(!forge_test_blockers(&c).is_empty(), "{host}");
    }
}

// CR 608.2b–c. The target must have flying when the spell starts
// resolving. Removing flying as the first instruction cannot make the
// target illegal for the second.
#[test]
fn target_legality_is_not_rechecked_between_instructions() {
    let unit = card("Test Bird", "Creature Bird", "PT:1/2\nK:Flying");
    let hit = card(
        "Test Drop",
        "Instant",
        "A:SP$ Debuff | ValidTgts$ Creature.withFlying | Keywords$ Flying | SubAbility$ Hit | SpellDescription$ Text.\n\
        SVar:Hit:DB$ DealDamage | Defined$ Targeted | NumDmg$ 2",
    );
    let loss = card(
        "Test Downdraft",
        "Instant",
        "A:SP$ Debuff | ValidTgts$ Creature | Keywords$ Flying | SpellDescription$ Text.",
    );
    for response in [false, true] {
        let mut sc = scenario(&[&unit, &hit, &loss]);
        let id = sc.card(P1, Zone::Battlefield, "Test Bird");
        sc.cards(P0, Zone::Hand, &["Test Drop", "Test Downdraft"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Drop").target_object(id).pay();
        if response {
            s.cast("Test Downdraft").target_object(id).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.objects.contains_key(&id), response);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(response)
        );
    }
}

const HINGE: &str = "Name:Test Hinge Lever\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Tap | Cost$ T | ValidTgts$ Permanent | SubAbility$ Open | SpellDescription$ Text.\n\
 SVar:Open:DB$ Untap | ValidTgts$ Permanent | TargetUnique$ True\nOracle:Text.";

#[test]
fn cr_608_2b_separate_tap_and_untap_keep_their_own_slots() {
    let rip = card(
        "Test Hinge Cut",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    for (remove_first, remove_second, already_tapped) in [
        (false, false, false),
        (false, false, true),
        (true, false, false),
        (false, true, false),
        (true, true, false),
    ] {
        let mut sc = scenario(&[HINGE, &rip]);
        let lever = sc.card(P0, Zone::Battlefield, "Test Hinge Lever");
        let first = sc.card(P1, Zone::Battlefield, "Test Golem");
        let second = sc.card(P0, Zone::Battlefield, "Test Golem");
        sc.tapped(second);
        if already_tapped {
            sc.tapped(first);
        }
        sc.cards(P0, Zone::Hand, &["Test Hinge Cut", "Test Hinge Cut"]);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(lever)).join(" ").to_lowercase();
        assert!(
            words.contains("tap target permanent, then untap another target permanent"),
            "{words}"
        );
        s.activate("Test Hinge Lever").target_object(first);
        assert!(!s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(first)
            }));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.target_object(second).pay();
            for (remove, id) in [(remove_first, first), (remove_second, second)] {
                if remove {
                    game.cast("Test Hinge Cut")
                        .target_object(id)
                        .pay()
                        .pass_all();
                }
            }
            game.pass_all();
            assert!(game.st.stack.is_empty());
            if !remove_first {
                assert!(game.st.object(first).tapped);
            }
            if !remove_second {
                assert!(!game.st.object(second).tapped);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn refuse_mixed_distinct_tap_and_untap_groups() {
    for other in [
        HINGE.replace("TargetUnique$ True", "TargetUnique$ False"),
        HINGE.replace("Permanent | TargetUnique", "Creature | TargetUnique"),
        HINGE.replace("TargetUnique$ True", "TargetUnique$ True | TargetMin$ 0"),
        HINGE.replace("DB$ Untap", "DB$ Tap"),
        HINGE.replace("AB$ Tap", "AB$ Untap"),
    ] {
        assert!(!forge_test_blockers(&other).is_empty(), "{other}");
    }
}
