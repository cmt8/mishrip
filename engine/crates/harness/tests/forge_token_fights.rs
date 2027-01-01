//! D-776. See docs/rules-notes/d776-token-fights.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::DamageTarget,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const AMBUSH: &str = "Name:Test Forest Ambush\nManaCost:0\nTypes:Sorcery\n\
A:SP$ RepeatEach | RepeatCards$ Creature.OppCtrl | ChooseOrder$ True | UseImprinted$ True | RepeatSubAbility$ Make | ChangeZoneTable$ True | SpellDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_shadow | TokenOwner$ You | RememberTokens$ True | SubAbility$ Clash\n\
SVar:Clash:DB$ Fight | Defined$ Imprinted & Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SHADOW: &str = "Name:Test Shadow Lynx\nManaCost:no cost\nTypes:Creature Cat\nPT:4/4\nOracle:";
const SHELL: &str =
    "Name:Test Tall Shell\nManaCost:1\nTypes:Creature Turtle\nPT:2/6\nK:Hexproof\nOracle:Hexproof";
const DUCK: &str =
    "Name:Test Forest Duck\nManaCost:1\nTypes:Creature Bird\nPT:3/5\nK:Lifelink\nOracle:Lifelink";
const WOLF: &str = "Name:Test Forest Wolf\nManaCost:1\nTypes:Creature Wolf\nPT:4/3\nOracle:";
const DOUBLE: &str = "Name:Test Forest Mirror\nManaCost:1\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[AMBUSH, SHELL, DUCK, WOLF, DOUBLE],
            &[("test_shadow", SHADOW)],
        ),
        776,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Tall Shell");
    sc.card(A, Hand, "Test Forest Ambush");
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn hit(s: &Script, from: ObjectId, to: ObjectId, n: u32) -> usize {
    s.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Object(recipient),amount,combat:false} if *source==from&&*recipient==to&&*amount==n))
}
#[test]
fn one_distinct_fighter_per_opposing_creature_even_with_extra_tokens() {
    for twice in [false, true] {
        let mut sc = setup();
        let turtle = sc.card(B, Battlefield, "Test Tall Shell");
        let duck = sc.card(C, Battlefield, "Test Forest Duck");
        if twice {
            sc.card(A, Battlefield, "Test Forest Mirror");
        }
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, "Test Forest Ambush").unwrap();
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("creature your opponents control")
                && text.contains("fights a different one"),
            "{text}"
        );
        s.cast("Test Forest Ambush").pass_all();
        let made = tokens(&s);
        assert_eq!(made.len(), if twice { 4 } else { 2 });
        assert_eq!(s.kind(), ChoiceKind::ChooseFighter { other: turtle });
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), made.len());
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("second token", |_, o| {
                *o == OptionDesc::Card { card: made[1] }
            });
            if twice {
                assert_eq!(g.kind(), ChoiceKind::ChooseFighter { other: duck });
                assert_eq!(g.options().len(), 3);
                assert!(!g.has(|_, o| *o == OptionDesc::Card { card: made[1] }));
                g.pick("first token", |_, o| {
                    *o == OptionDesc::Card { card: made[0] }
                });
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.count(|e| matches!(e, Event::DamageDealt { .. })), 4);
            for (id, to, power) in [(made[1], turtle, 2), (made[0], duck, 3)] {
                assert_eq!(hit(g, id, to, 4), 1);
                assert_eq!(hit(g, to, id, power), 1);
            }
            assert_eq!(g.st.player(C).life, 43);
            assert!(
                made.iter()
                    .skip(2)
                    .all(|&id| g.st.object(id).damage_marked == 0)
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn forced_and_empty_pairings_never_prompt() {
    for wolf in [true, false] {
        let mut sc = setup();
        let target = wolf.then(|| sc.card(B, Battlefield, "Test Forest Wolf"));
        let mut s = Script::new(sc.build());
        s.cast("Test Forest Ambush").pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(tokens(&s).is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::DamageDealt { .. })),
            if wolf { 2 } else { 0 }
        );
        if let Some(target) = target {
            assert!(!s.st.still_there(target));
        }
    }
}
#[test]
fn require_both_exact_fighters_and_disjoint_token_groups() {
    for text in [
        AMBUSH.replace("Creature.OppCtrl", "Creature"),
        AMBUSH.replace("RememberTokens$ True", "RememberTokens$ False"),
        AMBUSH.replace("Imprinted & Remembered", "Remembered"),
        AMBUSH.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
