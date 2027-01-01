//! D-734. Loss and sacrifice by one variable group of players.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, mana::ManaType,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Toll Keeper";
const KEEPER: &str = "Name:Test Toll Keeper\nManaCost:B\nTypes:Creature Cleric\nPT:1/3\n\
A:AB$ LoseLife | Cost$ T Sac<2/Creature.Other/other creature> | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ Seats | LifeAmount$ 3 | SubAbility$ S | SpellDescription$ Text.\n\
SVar:Seats:PlayerCountPlayers$Amount\n\
SVar:S:DB$ Sacrifice | SacValid$ Creature | Defined$ Targeted | Amount$ 1 | SubAbility$ M\n\
SVar:M:DB$ Mana | Produced$ B | Amount$ 2 | SubAbility$ D\nSVar:D:DB$ Draw\nOracle:Text.";
const BODY: &str = "Name:Test Debt Token\nManaCost:1\nTypes:Creature Golem\nPT:1/1\nOracle:";
const SHIELD: &str = "Name:Test Retreat\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";

fn activate(players: &[PlayerId], bodies: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[KEEPER, BODY, SHIELD], &[]),
        734,
    );
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Zone::Battlefield, NAME);
    sc.card(B, Zone::Hand, "Test Retreat");
    for p in [A, B, C] {
        sc.library(p, "Forest", 4);
    }
    for p in [A, B, C] {
        if p == A || bodies {
            sc.cards(
                p,
                Zone::Battlefield,
                &["Test Debt Token", "Test Debt Token"],
            );
        }
    }
    let mut s = Script::new(sc.build());
    let def = s.st.card_def(source);
    let text = card_model::describe::ability_text(def, &def.abilities[0]);
    assert_eq!(text.matches("target players").count(), 1, "{text}");
    assert!(
        text.contains("each of those players sacrifices a creature"),
        "{text}"
    );
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source:s,..}if *s==source)));
    s.activate(NAME);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    let choices = players
        .iter()
        .map(|&p| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Player(p),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(choices));
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: source }));
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(s.st.zones.graveyards[0].len(), 2);
    assert_eq!(player_view(&s.st, C).stack[0].targets.len(), players.len());
    reward(&s, false);
    s
}
fn reward(s: &Script, earned: bool) {
    assert_eq!(
        s.st.player(A).mana_pool.amounts[ManaType::Black.index()],
        2 * u32::from(earned)
    );
    assert_eq!(s.st.zones.hands[0].len(), usize::from(earned));
}

#[test]
fn no_targets_and_a_player_with_no_creatures() {
    for players in [vec![], vec![B]] {
        let mut s = activate(&players, false);
        s.pass_all();
        assert_eq!(
            s.st.player(B).life,
            if players.is_empty() { 40 } else { 37 }
        );
        reward(&s, true);
    }
}
#[test]
fn loss_then_apnap_choices_then_simultaneous_sacrifices_then_reward() {
    let mut s = activate(&[C, B, A], true);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, A));
    assert_eq!(s.options().len(), 1);
    for p in [A, B, C] {
        assert_eq!(s.st.player(p).life, 37);
    }
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.who(), C);
    assert_eq!(s.st.zones.graveyards[0].len(), 2);
    assert!(s.st.zones.graveyards[1].is_empty());
    reward(&s, false);
    let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.respond(Response::Pick(vec![0]));
        assert_eq!(game.st.zones.graveyards[0].len(), 3);
        for i in [1, 2] {
            assert_eq!(game.st.zones.graveyards[i].len(), 1);
        }
        reward(game, true);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn losing_every_target_prevents_mana_and_draw() {
    for extra in [false, true] {
        let mut s = activate(if extra { &[B, C] } else { &[B] }, false);
        s.pass().cast("Test Retreat").pass_all().pass_all();
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.player(C).life, if extra { 37 } else { 40 });
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!extra)
        );
        reward(&s, extra);
    }
}
#[test]
fn no_ambiguous_later_references_or_different_maxima() {
    for card in [
        KEEPER.replace("DB$ Draw", "DB$ Draw | Defined$ Targeted"),
        KEEPER.replace("PlayerCountPlayers$Amount", "PlayerCountOpponents$Amount"),
        KEEPER.replace("Defined$ Targeted", "Defined$ TriggeredPlayer"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
