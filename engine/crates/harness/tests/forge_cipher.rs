//! D-1301. Spell cards can encode a particular bearer, copies cannot.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Light Code";
const CODE: &str = "Name:Test Light Code
ManaCost:0
Types:Sorcery
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
K:Cipher
Oracle:You gain 2 life.\\nCipher";
const BEAR: &str = "Name:Test Quiet Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/3\nOracle:";
const SHADE: &str =
    "Name:Test Shadow\nManaCost:0\nTypes:Creature Shade\nPT:1/2\nK:Shroud\nOracle:Shroud";
const COPY: &str = "Name:Test Repeat\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Keep\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Halt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const SPARK: (&str, &str) = (
    "r_1_1_test_spark",
    "Name:Test Spark\nManaCost:no cost\nColors:red\nTypes:Creature Elemental\nPT:1/1\nOracle:",
);
fn setup(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, BEAR, SHADE, COPY, TAKE, REMOVE, STOP], &[SPARK]),
        1301,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn encode(s: &mut Script, id: ObjectId) -> ObjectId {
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Encode);
    s.pick("bearer", |_, o| *o == OptionDesc::Card { card: id });
    let exiled = *s.st.zones.exile.last().unwrap();
    assert_eq!(s.name(exiled), NAME);
    for p in [A, B] {
        assert_eq!(
            player_view(&s.st, p).exile.last().unwrap().encoded_on,
            Some(id)
        );
    }
    exiled
}
fn hit(s: &mut Script, attacker: ObjectId, victim: PlayerId) {
    for _ in 0..100 {
        if !s.st.stack.is_empty() || s.kind() == ChoiceKind::OrderTriggers {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers if s.st.turn.active != victim => {
                s.pick("attack", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker,
                        defender: victim,
                    }
                })
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("no damage trigger")
}
fn cast_copy(s: &mut Script, player: PlayerId) {
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), player);
    s.pick("copy", |_, o| *o == OptionDesc::Accept);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.stack.len(), 1);
    let id = s.st.stack[0].id;
    assert!(s.st.object(id).spell_copy);
    assert_eq!(s.st.stack[0].controller, player);
    assert_eq!(
        s.count(|e| matches!(e,Event::CastWhileResolving{spell,free:true,..} if *spell==id)),
        1
    );
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn choose_on_resolution_without_targeting_and_repeat_after_a_save() {
    let mut sc = setup(CODE);
    let shade = sc.card(A, Battlefield, "Test Shadow");
    sc.card(B, Battlefield, "Test Quiet Bear");
    let mut s = Script::new(sc.build());
    let old = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(old)).join(" ");
    assert!(
        text.contains("Cipher") && text.contains("encoded on a creature you control"),
        "{text}"
    );
    assert!(
        rules_text(s.st.card_def(old))
            .last()
            .unwrap()
            .starts_with("Cipher")
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.kind(), ChoiceKind::Encode);
    assert_eq!(s.options(), [OptionDesc::Card { card: shade }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        let donor = g.st.zones.exile[0];
        assert_eq!(player_view(&g.st, B).exile[0].encoded_on, Some(shade));
        hit(g, shade, B);
        assert_eq!(g.st.player(B).life, 39);
        cast_copy(g, A);
        assert_eq!(g.st.player(A).life, 44);
        assert_eq!(g.st.zones.exile, [donor]);
        assert!(g.st.objects.values().all(|o| !o.spell_copy));
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_bearers_new_controller_casts_the_copy_without_owning_the_card() {
    let mut sc = setup(CODE);
    let bear = sc.card(A, Battlefield, "Test Quiet Bear");
    sc.card(B, Hand, "Test Keep");
    let mut s = Script::new(sc.build());
    let ex = encode(&mut s, bear);
    s.pass()
        .cast("Test Keep")
        .target_object(bear)
        .pay()
        .pass_all();
    hit(&mut s, bear, A);
    cast_copy(&mut s, B);
    assert_eq!(s.st.player(B).life, 42);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.object(ex).owner, A);
}
#[test]
fn the_bearer_can_leave_after_damage_without_erasing_the_pending_trigger() {
    let mut sc = setup(CODE);
    let bear = sc.card(A, Battlefield, "Test Quiet Bear");
    sc.card(A, Hand, "Test Erase");
    let mut s = Script::new(sc.build());
    let ex = encode(&mut s, bear);
    hit(&mut s, bear, B);
    s.cast("Test Erase").target_object(bear).pay().pass_all();
    assert_eq!(player_view(&s.st, B).exile[0].encoded_on, None);
    cast_copy(&mut s, A);
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(s.st.zones.exile, [ex]);
}
#[test]
fn a_new_token_can_carry_the_spell_that_created_it() {
    let text = CODE
        .replace(
            "GainLife | LifeAmount$ 2",
            "Token | TokenScript$ r_1_1_test_spark",
        )
        .replace("You gain 2 life.", "Create a token.");
    let mut s = Script::new(setup(&text).build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Encode);
    let token = s.st.zones.battlefield[0];
    assert_eq!(s.options(), [OptionDesc::Card { card: token }]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(player_view(&s.st, B).exile[0].encoded_on, Some(token));
}
#[test]
fn copying_and_casting_are_independently_optional() {
    for create in [false, true] {
        let mut sc = setup(CODE);
        let bear = sc.card(A, Battlefield, "Test Quiet Bear");
        let mut s = Script::new(sc.build());
        let ex = encode(&mut s, bear);
        hit(&mut s, bear, B);
        s.pass_all();
        if create {
            s.pick("copy", |_, o| *o == OptionDesc::Accept);
            assert_eq!(s.st.zones.exile.len(), 2);
            s.respond(Response::Pick(vec![]));
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.player(A).life, 42);
        assert_eq!(s.st.zones.exile, [ex]);
        assert_eq!(player_view(&s.st, A).exile[0].encoded_on, Some(bear));
    }
}
#[test]
fn decline_copy_and_counter_keep_the_graveyard_destination() {
    for choice in 0..4 {
        let mut sc = setup(CODE);
        if choice > 0 {
            sc.card(A, Battlefield, "Test Quiet Bear");
        }
        sc.cards(A, Hand, &["Test Repeat", "Test Halt"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay();
        if choice == 2 {
            s.cast("Test Repeat")
                .target(NAME)
                .pay()
                .pass_all()
                .pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.player(A).life, 42);
        }
        if choice == 3 {
            s.cast("Test Halt").target(NAME).pay().pass_all();
        } else {
            s.pass_all();
            if choice != 0 {
                assert_eq!(s.kind(), ChoiceKind::Encode);
                s.respond(Response::Pick(vec![]));
            }
        }
        assert!(s.st.zones.exile.is_empty());
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert_eq!(s.st.player(A).life, [42, 42, 44, 40][choice]);
    }
}
#[test]
fn malformed_or_conflicting_cipher_is_rejected() {
    for bad in [
        CODE.replace("K:Cipher", "K:Cipher\nK:Rebound"),
        CODE.replace("K:Cipher", "K:Cipher:1"),
        CODE.replace("K:Cipher", "K:Cipher\nK:Cipher"),
        BEAR.replace("Oracle:", "K:Cipher\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_second_copy_of_the_same_card_grants_an_independent_trigger() {
    use engine_core::{
        replacement::{MoveCause, Proposed},
        testing::perform_batch,
    };
    let mut sc = setup(CODE);
    sc.card(A, Hand, NAME);
    let bear = sc.card(A, Battlefield, "Test Quiet Bear");
    let mut s = Script::new(sc.build());
    let first = encode(&mut s, bear);
    let second = encode(&mut s, bear);
    hit(&mut s, bear, B);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    // Removing just one donor stops that copy. Whichever trigger
    // resolves first, the other donor must still be usable.
    perform_batch(
        &mut s.st,
        vec![Proposed::moving(first, Graveyard, MoveCause::Rule)],
    );
    assert_eq!(s.st.zones.exile, [second]);
    let mut copies = 0;
    for _ in 0..2 {
        s.pass_all();
        if s.kind() == ChoiceKind::MayAbility {
            s.pick("copy", |_, o| *o == OptionDesc::Accept);
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            s.respond(Response::Pick(vec![0])).pass_all();
            copies += 1;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
    assert_eq!(copies, 1);
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(s.st.zones.exile, [second]);
    assert_eq!(player_view(&s.st, A).exile[0].encoded_on, Some(bear));
    s.st.check_invariants().unwrap();
}

#[test]
fn exiling_the_card_again_does_not_restore_an_old_encoding() {
    use engine_core::{
        replacement::{MoveCause, Proposed},
        testing::perform_batch,
    };
    let mut sc = setup(CODE);
    let bear = sc.card(A, Battlefield, "Test Quiet Bear");
    let mut s = Script::new(sc.build());
    let donor = encode(&mut s, bear);
    hit(&mut s, bear, B);
    perform_batch(
        &mut s.st,
        vec![Proposed::moving(donor, Graveyard, MoveCause::Rule)],
    );
    let moved = s.find(A, Graveyard, NAME).unwrap();
    perform_batch(
        &mut s.st,
        vec![Proposed::moving(moved, Exile, MoveCause::Rule)],
    );
    assert_ne!(s.st.zones.exile, [donor]);
    assert_eq!(player_view(&s.st, A).exile[0].encoded_on, None);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).life, 42);
    s.st.check_invariants().unwrap();
}
