//! D-198. Invented games for printed and granted riot.
//! See docs/rules-notes/d198-riot.md.

use card_model::{AbilityDef, CounterKind, Keyword, ReplaceWith};
use engine_core::client::Seat;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::view::seat_view;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Robin\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nOracle:";
const RIOT: &str =
    "Name:Test Cardinal\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Riot\nOracle:Riot";
const GRANT: &str = "Name:Test Drum\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Creature.!token+YouCtrl | AddKeyword$ Riot | Description$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Reflection\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Withdraw\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: &str = "Name:Test Flock\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Token | TokenScript$ test_w_1_1_wren | TokenAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WREN: &str = "Name:Test Wren\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![BIRD, RIOT, COPY, BOUNCE, TOKENS];
    cards.extend_from_slice(extra);
    let catalog = forge_test_catalog(&cards, &[("test_w_1_1_wren", WREN)]);
    let mut sc = Scenario::new(GameConfig::commander(2), catalog, 198);
    for player in [A, B] {
        sc.library(player, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn choose(s: &mut Script, counter: bool) {
    let ChoiceKind::AsEnters { ability, .. } = s.kind() else {
        panic!("expected riot, got {:?}", s.kind())
    };
    assert!(matches!(
        s.st.catalog.ability(ability),
        AbilityDef::Replacement {
            with: ReplaceWith::Riot,
            ..
        }
    ));
    assert_eq!(s.who(), A);
    assert_eq!(s.options(), [OptionDesc::Accept, OptionDesc::Decline]);
    s.respond(Response::Pick(vec![usize::from(!counter)]));
}

fn check(s: &Script, id: ObjectId, counters: u32, haste: bool) {
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), counters);
    assert_eq!(chars(&s.st, id).has(Keyword::Haste), haste);
}

fn bird(s: &Script) -> ObjectId {
    s.find(A, Zone::Battlefield, "Test Cardinal").unwrap()
}

#[test]
fn a_choice_as_it_enters_with_validation_replay_and_views() {
    for counter in [true, false] {
        let mut sc = scene(&[]);
        sc.card(A, Zone::Hand, "Test Cardinal");
        let mut s = Script::new(sc.build());
        s.cast("Test Cardinal").pass_all();
        assert!(s.find(A, Zone::Battlefield, "Test Cardinal").is_none());
        let view = player_view(&s.st, A);
        assert_eq!(view.decision.as_ref(), Some(s.decision()));
        let spectator = seat_view(&s.st, Seat::Spectator);
        assert_eq!(spectator.waiting, Some((A, s.kind())));
        assert!(spectator.decision.is_none());
        let mut agent = ai::HeuristicAgent::new(4, s.st.catalog.clone());
        assert_eq!(agent.decide(&view, s.decision()), Response::Pick(vec![0]));
        let old = s.st.state_hash();
        for invalid in [vec![], vec![0, 1], vec![2]] {
            assert!(step(&mut s.st, Response::Pick(invalid)).is_err());
            assert_eq!(s.st.state_hash(), old);
        }
        let mut restored = load_json(&save_json(&s.st)).unwrap();
        let mut clone = s.st.clone();
        let response = Response::Pick(vec![usize::from(!counter)]);
        let x = step(&mut restored, response.clone()).unwrap();
        let y = step(&mut clone, response).unwrap();
        assert_eq!(x.truth, y.truth);
        assert_eq!(x.next, y.next);
        choose(&mut s, counter);
        assert_eq!(s.st.state_hash(), restored.state_hash());
        check(&s, bird(&s), counter as u32, !counter);
    }
}

#[test]
fn two_identical_granters_and_one_printed_instance_work_independently() {
    let mut sc = scene(&[GRANT]);
    sc.cards(A, Zone::Battlefield, &["Test Drum"; 2]);
    sc.card(A, Zone::Hand, "Test Cardinal");
    let mut s = Script::new(sc.build());
    s.cast("Test Cardinal").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.options().len(), 3);
    s.pick("second grant", |_, o| {
        matches!(o, OptionDesc::Replacement { nth: 1, .. })
    });
    choose(&mut s, false);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "first grant",
        |_, o| matches!(o, OptionDesc::Replacement { ability, .. } if ability.granted),
    );
    choose(&mut s, true);
    choose(&mut s, true);
    check(&s, bird(&s), 2, true);
}

#[test]
fn a_counter_placement_replacement_applies_to_the_chosen_counter() {
    let amplify = "Name:Test Amplifier\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Double | Description$ Text.\n\
        SVar:Double:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
        SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
    let mut sc = scene(&[amplify]);
    sc.card(A, Zone::Battlefield, "Test Amplifier");
    sc.card(A, Zone::Hand, "Test Cardinal");
    let mut s = Script::new(sc.build());
    s.cast("Test Cardinal").pass_all();
    choose(&mut s, true);
    check(&s, bird(&s), 2, false);
}

#[test]
fn gained_haste_survives_the_granter_but_does_not_copy_or_follow_a_zone_change() {
    let mut sc = scene(&[GRANT]);
    let drum = sc.card(A, Zone::Battlefield, "Test Drum");
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Robin",
            "Test Withdraw",
            "Test Reflection",
            "Test Withdraw",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Robin").pass_all();
    choose(&mut s, false);
    let robin = s.find(A, Zone::Battlefield, "Test Robin").unwrap();
    s.cast("Test Withdraw").target_object(drum).pass_all();
    check(&s, robin, 0, true);
    s.cast("Test Reflection").target_object(robin).pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| s.st.object(*id).is_token)
            .unwrap();
    check(&s, token, 0, false);
    s.cast("Test Withdraw").target_object(robin).pass_all();
    s.cast("Test Robin").pass_all();
    let back =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| *id != token)
            .unwrap();
    assert_ne!(robin, back);
    check(&s, back, 0, false);
}

#[test]
fn a_copy_has_its_own_riot_choice() {
    let mut sc = scene(&[]);
    sc.cards(A, Zone::Hand, &["Test Cardinal", "Test Reflection"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Cardinal").pass_all();
    choose(&mut s, true);
    let original = bird(&s);
    s.cast("Test Reflection").target_object(original).pass_all();
    choose(&mut s, false);
    let token =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| s.st.object(*id).is_token)
            .unwrap();
    check(&s, original, 1, false);
    check(&s, token, 0, true);
}

#[test]
fn copy_replacement_precedes_a_possible_riot_grant() {
    let mimic = "Name:Test Mimic\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\n\
        K:ETBReplacement:Copy:Imitate:Optional\n\
        SVar:Imitate:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
    let grant = GRANT.replace("Creature.!token+YouCtrl", "Shapeshifter.YouCtrl");
    let mut sc = scene(&[mimic, &grant]);
    sc.card(A, Zone::Battlefield, "Test Drum");
    let robin = sc.card(B, Zone::Battlefield, "Test Robin");
    sc.card(A, Zone::Hand, "Test Mimic");
    let mut s = Script::new(sc.build());
    s.cast("Test Mimic").pass_all();
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: robin });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let copy = s.find(A, Zone::Battlefield, "Test Mimic").unwrap();
    assert_eq!(chars(&s.st, copy).name, "Test Robin");
    check(&s, copy, 0, false);
}

#[test]
fn grant_checks_token_status_and_allows_independent_choices_in_one_batch() {
    for grant_tokens in [false, true] {
        let grant = if grant_tokens {
            GRANT.replace("!token+", "")
        } else {
            GRANT.to_string()
        };
        let mut sc = scene(&[&grant]);
        sc.card(A, Zone::Battlefield, "Test Drum");
        sc.card(A, Zone::Hand, "Test Flock");
        let mut s = Script::new(sc.build());
        s.cast("Test Flock").pass_all();
        if grant_tokens {
            choose(&mut s, false);
            assert_eq!(s.st.zones.battlefield.len(), 1);
            let mut copy = load_json(&save_json(&s.st)).unwrap();
            step(&mut copy, Response::Pick(vec![0])).unwrap();
            choose(&mut s, true);
            assert_eq!(copy.state_hash(), s.st.state_hash());
        }
        let tokens: Vec<_> =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .filter(|id| s.st.object(*id).is_token)
                .collect();
        assert_eq!(tokens.len(), 2);
        check(&s, tokens[0], 0, grant_tokens);
        check(&s, tokens[1], grant_tokens as u32, false);
    }
}

#[test]
fn an_entry_effect_can_remove_riot_before_the_choice() {
    let recall = "Name:Test Wake\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | StaticEffect$ Change | SpellDescription$ Text.\n\
        SVar:Change:Mode$ Continuous | Affected$ Card.IsRemembered | RemoveAllAbilities$ True\nOracle:Text.";
    let mut sc = scene(&[recall]);
    let grave = sc.card(A, Zone::Graveyard, "Test Cardinal");
    sc.card(A, Zone::Hand, "Test Wake");
    let mut s = Script::new(sc.build());
    s.cast("Test Wake").target_object(grave).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    check(&s, bird(&s), 0, false);
}

#[test]
fn incomplete_riot_forms_stay_blocked() {
    for bad in [
        RIOT.replace("K:Riot", "K:Riot:2"),
        GRANT.replace("Riot", "Riot & Mystery"),
        GRANT.replace("Affected$", "AffectedZone$ Graveyard | Affected$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2561. Each suspension keeps earlier answers and every outstanding
// entrant. No permanent appears until the whole batch is ready.
#[test]
fn restore_each_pause_in_one_batch_of_independent_entry_choices() {
    let choices = [true, false, false, true, false, true, true, false];
    let grant = GRANT.replace(".!token+", ".");
    let flock = TOKENS.replace("TokenAmount$ 2", &format!("TokenAmount$ {}", choices.len()));
    let catalog = forge_test_catalog(&[&grant, &flock], &[("test_w_1_1_wren", WREN)]);
    let mut sc = Scenario::new(GameConfig::commander(2), catalog, 2561);
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc.card(A, Zone::Battlefield, "Test Drum");
    sc.card(A, Zone::Hand, "Test Flock");
    let mut live = Script::new(sc.build());
    live.cast("Test Flock").pass_all();
    for counter in choices {
        assert_eq!(live.st.zones.battlefield.len(), 1);
        let mut resumed = Script::new(load_json(&save_json(&live.st)).unwrap());
        assert_eq!(live.decision(), resumed.decision());
        let start = live.events.len();
        choose(&mut live, counter);
        choose(&mut resumed, counter);
        assert_eq!(live.st.state_hash(), resumed.st.state_hash());
        assert_eq!(&live.events[start..], resumed.events.as_slice());
    }
    let tokens = live
        .st
        .zones
        .battlefield
        .iter()
        .filter(|&&id| live.st.object(id).is_token);
    assert_eq!(tokens.clone().count(), choices.len());
    for (&id, counter) in tokens.zip(choices) {
        check(&live, id, u32::from(counter), !counter);
    }
}
