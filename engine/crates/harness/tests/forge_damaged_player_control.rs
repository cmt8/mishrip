//! D-2802. CR 109.5, 118.12, 400.7, 603.3a, 611.2a, 701.7, 800.4a.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MOTH: &str = "Test Field Moth";
const TAKE: &str = "Test Field Loan";
const FALL: &str = "Test Field Fall";
const FLIER: &str = "Name:Test Field Moth\nManaCost:1 U\nTypes:Creature Insect\nPT:2/3\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Flying | Condition$ PlayerTurn | Description$ Text.\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Move | TriggerDescription$ Text.\n\
SVar:Move:DB$ GainControl | Defined$ Self | NewController$ TriggeredTarget | RememberControlled$ True | SubAbility$ Gift\n\
SVar:Gift:DB$ Draw | NumCards$ N | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Make\n\
SVar:Make:DB$ Token | TokenScript$ test_field_token | TokenAmount$ N | TokenTapped$ True | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Tax\n\
SVar:Tax:DB$ LoseLife | Defined$ You | LifeAmount$ N | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:N:TriggerCount$DamageAmount\nOracle:Text.";
const TOKENS: &[(&str, &str)] = &[(
    "test_field_token",
    "Name:Test Field Seed\nManaCost:no cost\nColors:green\nTypes:Creature Plant\nPT:1/1\nOracle:",
)];
const TWICE: &str = "Name:Test Field Twin\nManaCost:0\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const KILL: &str = "Name:Test Field Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BORROW: &str = "Name:Test Field Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | SpellDescription$ Text.\nOracle:Gain control of target creature until end of turn.";
fn hit(lethal: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[FLIER, TWICE, KILL, BORROW], TOKENS),
        2802,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    let id = sc.card(A, Battlefield, MOTH);
    sc.card(A, Battlefield, "Test Field Twin");
    sc.card(A, Hand, FALL);
    sc.card(B, Hand, TAKE);
    sc.card(C, Hand, TAKE);
    if lethal {
        sc.life(B, 2);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("that player gains control") && text.contains("If they do"),
        "{text}"
    );
    assert!(chars(&s.st, id).has(Keyword::Flying));
    for _ in 0..40 {
        if !s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority {
            assert_eq!(s.st.stack[0].facts.amount, 2);
            return (s, id);
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack B", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            k => panic!("{k:?}"),
        };
    }
    panic!("no trigger");
}
fn rewards(s: &Script, n: usize) {
    assert_eq!(s.st.player(A).drawn_this_turn, n as u32);
    assert_eq!(s.st.player(A).life, 20 - n as i32);
    let tokens =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect::<Vec<_>>();
    assert_eq!(tokens.len(), 2 * n);
    for id in tokens {
        assert!(s.st.object(id).tapped);
        assert_eq!(chars(&s.st, id).controller, A);
    }
}
#[test]
fn original_controller_keeps_the_damage_amount_for_each_instruction() {
    let (mut s, id) = hit(false);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(chars(&g.st, id).controller, B);
        assert!(!chars(&g.st, id).has(Keyword::Flying));
        rewards(g, 2);
        assert_eq!(g.st.player(B).life, 18);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn control_effect_survives_an_earlier_loan_even_to_the_same_player() {
    for p in [B, C] {
        let (mut s, id) = hit(false);
        s.pass();
        if p == C {
            s.pass();
        }
        s.cast(TAKE).target_object(id).pass_all();
        assert_eq!(chars(&s.st, id).controller, p);
        s.pass_all();
        assert_eq!(chars(&s.st, id).controller, B);
        rewards(&s, 2);
        for _ in 0..15 {
            if s.st.turn.active == B {
                break;
            }
            s.pass_all();
        }
        assert_eq!(s.st.turn.active, B);
        assert_eq!(chars(&s.st, id).controller, B);
        assert!(chars(&s.st, id).has(Keyword::Flying));
    }
}
#[test]
fn either_participant_missing_stops_the_whole_payoff() {
    let (mut s, id) = hit(false);
    s.cast(FALL).target_object(id).pass_all().pass_all();
    assert!(!s.st.still_there(id));
    rewards(&s, 0);
    let (mut s, id) = hit(true);
    assert!(!s.st.in_game(B));
    s.pass_all();
    assert_eq!(chars(&s.st, id).controller, A);
    rewards(&s, 0);
}
#[test]
fn require_every_clause_to_read_the_same_payment() {
    assert!(forge_test_blockers_with_tokens(FLIER, TOKENS).is_empty());
    for bad in [
        FLIER.replace("TokenAmount$ N", "TokenAmount$ 1"),
        FLIER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        FLIER.replace("NewController$ TriggeredTarget", "NewController$ You"),
        FLIER.replace(
            "LifeAmount$ N | ConditionDefined$ Remembered | ",
            "LifeAmount$ N | ",
        ),
        FLIER.replace("RememberControlled$ True", "RememberControlled$ False"),
        FLIER.replace("ConditionCompare$ GE1", "ConditionCompare$ EQ0"),
    ] {
        assert!(
            !forge_test_blockers_with_tokens(&bad, TOKENS).is_empty(),
            "{bad}"
        );
    }
}
