//! D-1010. See docs/rules-notes/d1010-endure.md.
use card_model::{CardType, CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPIRIT: (&str, &str) = (
    "w_x_x_spirit",
    "Name:Test Hill Spirit\nManaCost:no cost\nTypes:Creature Spirit\nColors:white\nPT:*/*\nOracle:",
);
const WATCH: &str = "Name:Test Hill Watcher\nManaCost:2\nTypes:Creature Elf\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+!token+Other | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ Endure | Defined$ TriggeredCardLKICopy | Num$ Marks\nSVar:Marks:Count$CardCounters.ALL\nOracle:Text.";
const CUB: &str = "Name:Test Hill Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const SELF: &str = "Name:Test Hill Artist\nManaCost:0\nTypes:Creature Elf\nPT:1/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Pay | TriggerDescription$ Text.\n\
 SVar:Pay:DB$ LoseLife | Defined$ You | LifeAmount$ 1 | SubAbility$ Grow\n\
 SVar:Grow:DB$ Endure | Num$ 3\nOracle:Text.";
const TAKE: &str = "Name:Test Hill Treaty\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Hill Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHRINE: &str = "Name:Test Hill Blessing\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Types$ Enchantment | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const WALL: &str = "Name:Test Hill Barrier\nManaCost:0\nTypes:Creature Wall\nPT:0/4\nS:Mode$ CantPutCounter | ValidCard$ Creature.OppCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const TWICE: &str = "Name:Test Hill Echo\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\n\
 R:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, CUB, SELF, TAKE, LIFT, SHRINE, WALL, TWICE],
            &[SPIRIT],
        ),
        1010,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Hill Cub",
            "Test Hill Artist",
            "Test Hill Lift",
            "Test Hill Blessing",
        ],
    );
    sc.card(B, Hand, "Test Hill Treaty");
    sc
}
fn arrival(mut sc: Scenario, marked: bool) -> (Script, ObjectId, ObjectId) {
    let watcher = sc.card(A, Battlefield, "Test Hill Watcher");
    if marked {
        sc.counters(watcher, C::PlusOne, 1);
        sc.counters(watcher, C::CHARGE, 2);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Hill Cub").pass_all();
    let cub = s.find(A, Battlefield, "Test Hill Cub").unwrap();
    assert_eq!(s.st.stack.len(), 1);
    (s, watcher, cub)
}
fn spirits(s: &Script, player: PlayerId, n: usize) {
    let ids: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect();
    assert_eq!(ids.len(), n);
    for id in ids {
        let c = chars(&s.st, id);
        assert_eq!(c.name, "Test Hill Spirit");
        assert_eq!(c.controller, player);
        assert_eq!(s.st.object(id).owner, player);
        assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
    }
}
#[test]
fn count_all_kinds_on_a_departed_source_and_double_only_the_chosen_event() {
    for counters in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Hill Echo");
        let (mut s, watcher, cub) = arrival(sc, true);
        let text = rules_text(s.st.card_def(watcher)).join(" ");
        assert!(text.contains("it endures X"), "{text}");
        s.cast("Test Hill Lift")
            .target_object(watcher)
            .pass_all()
            .pass_all();
        assert_eq!(
            s.kind(),
            ChoiceKind::Endure {
                object: cub,
                count: 3
            }
        );
        let prompt = harness::text::decision_prompt(&player_view(&s.st, A), s.decision());
        assert!(
            prompt.contains("Test Hill Cub") && prompt.contains("3/3 white Spirit"),
            "{prompt}"
        );
        assert!(s.decision().validate(&Response::Pick(vec![0, 1])).is_err());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("endure", |_, o| {
                *o == if counters {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(
                g.st.object(cub).counters_of(C::PlusOne),
                if counters { 6 } else { 0 }
            );
            spirits(g, A, if counters { 0 } else { 2 });
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn changing_control_then_leaving_uses_the_enduring_permanents_last_controller() {
    for gone in [false, true] {
        let (mut s, _, cub) = arrival(scene(), true);
        s.pass()
            .cast("Test Hill Treaty")
            .target_object(cub)
            .pass_all();
        assert_eq!(chars(&s.st, cub).controller, B);
        if gone {
            s.cast("Test Hill Lift").target_object(cub).pass_all();
        }
        s.pass_all();
        if !gone {
            assert_eq!(s.who(), B);
            assert_eq!(
                s.kind(),
                ChoiceKind::Endure {
                    object: cub,
                    count: 3
                }
            );
            s.pick("token", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        spirits(&s, B, 1);
    }
}
#[test]
fn zero_means_no_action_but_prohibition_forces_a_spirit_for_a_positive_amount() {
    for marked in [false, true] {
        let mut sc = scene();
        sc.card(B, Battlefield, "Test Hill Barrier");
        let (mut s, _, cub) = arrival(sc, marked);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.object(cub).counters.is_empty());
        spirits(&s, A, usize::from(marked));
    }
    let (mut s, _, _) = arrival(scene(), false);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    spirits(&s, A, 0);
}
#[test]
fn the_source_can_endure_after_it_stops_being_a_creature() {
    let mut s = Script::new(scene().build());
    s.cast("Test Hill Artist").pass_all();
    let id = s.find(A, Battlefield, "Test Hill Artist").unwrap();
    s.cast("Test Hill Blessing")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(!chars(&s.st, id).is(CardType::Creature));
    assert_eq!(s.st.player(A).life, 39);
    assert_eq!(
        s.kind(),
        ChoiceKind::Endure {
            object: id,
            count: 3
        }
    );
    s.pick("counters", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 3);
}
#[test]
fn invalid_recipients_quantities_and_token_templates_stay_blocked() {
    for (script, template) in [
        (
            WATCH.replace("TriggeredCardLKICopy", "Targeted"),
            SPIRIT.1.into(),
        ),
        (WATCH.replace("Num$ Marks", "Num$ Unknown"), SPIRIT.1.into()),
        (
            WATCH.replace("Defined$ TriggeredCardLKICopy", "ValidTgts$ Creature"),
            SPIRIT.1.into(),
        ),
        (WATCH.into(), SPIRIT.1.replace("*/*", "1/1")),
    ] {
        let lib = card_db::forge::Library::build(
            &[("test".into(), script.clone())],
            &[(SPIRIT.0.into(), template)],
            None,
        );
        assert!(!lib.blocked.is_empty(), "{script}");
    }
}
