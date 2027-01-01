//! D-2571. A token template's own replacements apply before it has an ID.
use card_model::{CounterKind, Keyword};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    copy::ENTERING_TOKEN, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPAWN: &str = "Name:Test Hatch
ManaCost:0
Types:Instant
A:SP$ Token | TokenScript$ test_drake | TokenOwner$ You | SpellDescription$ Text.
Oracle:Text.";
const DRAGON: &str = "Name:Drake Token\nManaCost:no cost\nTypes:Creature Drake\nPT:1/1\nK:Flying\nK:Devour:2\nOracle:Flying, devour 2";
const FLEETING: &str = "Name:Hound Token\nManaCost:no cost\nTypes:Creature Hound\nColors:white\nPT:1/1\nK:Vanishing:3\nK:Prevent all damage that would be dealt to CARDNAME.\nOracle:Vanishing 3";
const CROWD: &str = "Name:Test Crowd\nManaCost:0\nTypes:Artifact\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const GROW: &str = "Name:Test Boost\nManaCost:0\nTypes:Artifact\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const RAY: &str = "Name:Test Ray\nManaCost:0\nTypes:Creature Fish\nPT:1/2\nK:Shroud\nOracle:Shroud";
const DROP: &str = "Name:Test Lapse\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ TIME | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(token: &str) -> Scenario {
    let mut s = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[SPAWN, CROWD, GROW, RAY, DROP, BOLT],
            &[("test_drake", token)],
        ),
        2571,
    );
    s.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        s.library(p, "Forest", 10);
    }
    s.card(A, Hand, "Test Hatch");
    s
}
fn tokens(g: &Script) -> Vec<ObjectId> {
    g.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| g.st.object(id).is_token)
        .collect()
}
fn offer(g: &Script, want: &[ObjectId]) {
    assert!(matches!(
        g.kind(),
        ChoiceKind::AsEnters {
            object: ENTERING_TOKEN,
            ..
        }
    ));
    assert_eq!(g.who(), A);
    assert_eq!(
        g.decision().prim,
        Primitive::PickN {
            min: 0,
            max: want.len()
        }
    );
    assert_eq!(
        g.options(),
        want.iter()
            .map(|&card| OptionDesc::Card { card })
            .collect::<Vec<_>>()
    );
    assert!(tokens(g).is_empty());
    assert!(!g.st.objects.contains_key(&ENTERING_TOKEN));
}
#[test]
fn doubled_devour_tokens_have_independent_choices_and_cannot_sacrifice_each_other() {
    let mut s = scene(DRAGON);
    let food = s.cards(A, Battlefield, &["Test Ray", "Test Ray", "Test Ray"]);
    s.card(A, Battlefield, "Test Crowd");
    s.card(A, Battlefield, "Test Boost");
    s.card(B, Battlefield, "Test Ray");
    let mut game = Script::new(s.build());
    game.cast("Test Hatch").pass_all();
    offer(&game, &food);
    game.respond(Response::Pick(vec![0]));
    offer(&game, &food[1..]);
    let mut saved = Script::new(load_json(&save_json(&game.st)).unwrap());
    for g in [&mut game, &mut saved] {
        g.respond(Response::Pick(vec![0, 1]));
        if g.kind() == ChoiceKind::OrderGraveyard {
            g.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.zones.graveyards[A.index()].len(), 4);
        assert!(g.find(B, Battlefield, "Test Ray").is_some());
        let ids = tokens(g);
        assert_eq!(ids.len(), 2);
        for (&id, n) in ids.iter().zip([4, 8]) {
            let c = chars(&g.st, id);
            assert!(c.has(Keyword::Flying));
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), n);
            assert_eq!(c.power, Some(1 + n as i32));
        }
        g.st.check_invariants().unwrap();
    }
    assert_eq!(saved.st.state_hash(), game.st.state_hash());
}
#[test]
fn no_meal_is_legal_whether_or_not_a_creature_was_available() {
    for available in [true, false] {
        let mut s = scene(DRAGON);
        s.card(B, Battlefield, "Test Ray");
        let meal = available.then(|| s.card(A, Battlefield, "Test Ray"));
        let mut game = Script::new(s.build());
        game.cast("Test Hatch").pass_all();
        if let Some(id) = meal {
            offer(&game, &[id]);
            game.respond(Response::Pick(vec![]));
            assert!(game.st.objects.contains_key(&id));
        }
        assert_eq!(game.kind(), ChoiceKind::Priority);
        assert_eq!(tokens(&game).len(), 1);
        assert_eq!(chars(&game.st, tokens(&game)[0]).power, Some(1));
    }
}
#[test]
fn a_token_enters_with_time_counters_then_vanishes_after_the_last_is_removed() {
    let mut s = scene(FLEETING);
    s.cards(A, Hand, &["Test Lapse", "Test Bolt"]);
    let mut game = Script::new(s.build());
    game.cast("Test Hatch").pass_all();
    let id = tokens(&game)[0];
    assert_eq!(game.st.object(id).counters_of(CounterKind::TIME), 3);
    game.cast("Test Bolt").target_object(id).pass_all();
    assert!(game.st.objects.contains_key(&id));
    game.cast("Test Lapse").target_object(id).pass_all();
    assert_eq!(game.st.object(id).counters_of(CounterKind::TIME), 0);
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert!(tokens(&game).is_empty());
    game.st.check_invariants().unwrap();
}

#[test]
fn a_keyword_and_the_quoted_damage_ability_must_belong_to_the_same_verified_template() {
    use harness::forge_test_blockers_with_tokens as check;
    let saga="Name:Test Two Hours
ManaCost:2
Types:Enchantment Saga
K:Chapter:2:Call,Delay
SVar:Call:DB$ Token | TokenScript$ test_drake | SpellDescription$ Text.
SVar:Delay:DB$ Effect | Triggers$ Watch | SpellDescription$ Text.
SVar:Watch:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Command | Execute$ Travel | TriggerDescription$ Text.
SVar:Travel:DB$ TimeTravel
Oracle:I — Create a 1/1 white Hound creature token with vanishing 3 and \"Prevent all damage that would be dealt to this creature.\"\\nII — Whenever a creature you control deals combat damage to a player this turn, time travel.";
    let fixture = [("test_drake", FLEETING)];
    assert_eq!(check(saga, &fixture), Vec::<String>::new());
    for bad in [
        saga.replace("vanishing 3", "vanishing 2"),
        saga.replace("Prevent all", "Prevent combat"),
        saga.replace("this creature.", "another creature."),
        saga.replace("white Hound", "blue Hound"),
    ] {
        assert!(
            check(&bad, &fixture)
                .iter()
                .any(|s| s.contains("says damage")),
            "{bad}"
        );
    }
    assert!(
        check(saga, &[("test_drake", DRAGON)])
            .iter()
            .any(|s| s.contains("says damage"))
    );
}

#[test]
fn unrelated_token_replacements_still_need_explicit_support() {
    let token = DRAGON.replace("Devour:2", "Riot");
    let lib = card_db::forge::Library::build(&[], &[("test_drake".into(), token)], None);
    assert!(
        lib.blocked_tokens["test_drake"]
            .iter()
            .any(|s| s.contains("token's own"))
    );
}
