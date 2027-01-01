//! D-1153. Two results bound independently to the same spell.
use ai::HeuristicAgent;
use card_model::describe::rules_text;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Twin Stones";
const HERO: &str = "Name:Test Tall Knight\nManaCost:1\nTypes:Creature Knight\nPT:2/20\nOracle:";
const ROLL: &str = "Name:Test Twin Stones\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ RollDice | Amount$ 2 | Sides$ 6 | ChosenSVar$ X | OtherSVar$ Y | SubAbility$ Hit | SpellDescription$ Text.\n\
 SVar:Hit:DB$ DamageAll | ValidCards$ Creature | NumDmg$ X | SubAbility$ Make\n\
 SVar:Make:DB$ Token | TokenAmount$ Y | TokenScript$ g_1_1_test_new_bear\nOracle:Text.";
const SEARCH: &str = "Name:Test Twin Stones\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ RollDice | Amount$ 2 | Sides$ 4 | ChosenSVar$ Chosen | OtherSVar$ Rest | SubAbility$ Make | SpellDescription$ Text.\n\
 SVar:Make:DB$ Token | TokenAmount$ Chosen | TokenScript$ g_1_1_test_new_bear | SubAbility$ Fetch\n\
 SVar:Fetch:DB$ ChangeZone | Origin$ Library | ChangeNum$ Rest | ChangeType$ Land.Basic | ChangeTypeDesc$ basic land | Destination$ Battlefield | Tapped$ True\nOracle:Text.";
const PAIR: &str = "Name:Test Twin Stones\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ RollDice | Amount$ 2 | Sides$ 1 | Modifier$ 1 | ChosenSVar$ X | OtherSVar$ Y | SubAbility$ Pay | SpellDescription$ Text.\n\
 SVar:Pay:DB$ LoseLife | LifeAmount$ X | Defined$ Opponent | SubAbility$ Gain\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ Y\nOracle:Text.";
const GUIDE: &str = "Name:Test Twin Charm\nManaCost:1\nTypes:Artifact\n\
 R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
 SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\n\
 T:Mode$ RolledDieOnce | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Best | TriggerDescription$ Text.\n\
 SVar:Best:DB$ GainLife | Defined$ You | LifeAmount$ N\nSVar:N:TriggerCountMax$Result\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "g_1_1_test_new_bear",
    "Name:Test New Bear\nManaCost:no cost\nColors:green\nTypes:Creature Bear\nPT:1/1\nOracle:",
);
fn scene(roll: &str, seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[roll, HERO, GUIDE], &[TOKEN]),
        seed,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn results(s: &Script) -> [u32; 2] {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseDie, A));
    assert!(player_view(&s.st, B).decision.is_none());
    let [
        OptionDesc::DieResult {
            position: 1,
            result: first,
        },
        OptionDesc::DieResult {
            position: 2,
            result: second,
        },
    ] = s.options()
    else {
        panic!("expected two results")
    };
    [*first, *second]
}
fn tokens(s: &Script) -> u32 {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.st.object(id).is_token)
        .count() as u32
}
#[test]
fn either_die_can_supply_the_damage_and_the_remaining_die_sets_the_token_count() {
    let mut different = false;
    for seed in 1153..1160 {
        let mut sc = scene(ROLL, seed);
        let knight = sc.card(B, Battlefield, "Test Tall Knight");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        for phrase in ["choose one result", "the chosen result", "the other result"] {
            assert!(words.contains(phrase), "{words}");
        }
        s.cast(NAME).pass_all();
        let pair = results(&s);
        different |= pair[0] != pair[1];
        assert_eq!(tokens(&s), 0);
        assert_eq!(s.st.object(knight).damage_marked, 0);
        let mut agent = HeuristicAgent::new(seed, s.st.catalog.clone());
        let response = agent.decide(&player_view(&s.st, A), s.decision());
        assert!(s.decision().validate(&response).is_ok());
        for chosen in 0..=1 {
            let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
            let mut spectator = EventView::new(&loaded.st, Seat::Spectator);
            loaded.respond(Response::Pick(vec![chosen]));
            assert_eq!(loaded.st.object(knight).damage_marked, pair[chosen]);
            assert_eq!(tokens(&loaded), pair[1 - chosen]);
            assert!(
                spectator
                    .redact(&loaded.events)
                    .contains(&Event::DieChosen {
                        player: A,
                        position: chosen as u8 + 1,
                        result: pair[chosen]
                    })
            );
            assert!(loaded.st.stack.is_empty());
        }
    }
    assert!(different);
}
#[test]
fn the_other_result_survives_the_search_and_hidden_zone_choice() {
    let mut s = Script::new(scene(SEARCH, 1153).build());
    s.cast(NAME).pass_all();
    let [other, chosen] = results(&s);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(tokens(&s), chosen);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(
        s.decision().prim,
        Primitive::PickN {
            min: 0,
            max: other as usize
        }
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick((0..other as usize).collect()));
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.st.object(id).tapped)
                .count(),
            other as usize
        );
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn ignored_results_leave_two_modified_choices_before_triggers_stack() {
    let mut sc = scene(PAIR, 1153);
    sc.card(A, Battlefield, "Test Twin Charm");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::IgnoreLowest);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(results(&s), [2, 2]);
    assert_eq!([A, B].map(|p| s.st.player(p).life), [20, 20]);
    assert_eq!(s.st.stack.len(), 1);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![2])).is_err());
    assert_eq!(hash, s.st.state_hash());
    s.respond(Response::Pick(vec![1]));
    assert_eq!([A, B].map(|p| s.st.player(p).life), [22, 18]);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 24);
}
#[test]
fn fail_closed_on_unbound_or_ambiguous_results() {
    assert!(forge_test_blockers(PAIR).is_empty());
    for bad in [
        PAIR.replace("Amount$ 2", "Amount$ 3"),
        PAIR.replace("ChosenSVar$ X | ", ""),
        PAIR.replace("OtherSVar$ Y | ", ""),
        PAIR.replace("OtherSVar$ Y", "OtherSVar$ X"),
        PAIR.replace("LifeAmount$ X", "LifeAmount$ Z"),
        PAIR.replace(
            "OtherSVar$ Y",
            "OtherSVar$ Y | UseDifferenceBetweenRolls$ True",
        ),
        PAIR.replace("OtherSVar$ Y", "OtherSVar$ Y | ResultSVar$ Total"),
        PAIR.replace(
            "OtherSVar$ Y",
            "OtherSVar$ Y | ResultSubAbilities$ Else:Pay",
        ),
        PAIR.replace("Oracle:Text.", "SVar:Y:Number$1\nOracle:Text."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
