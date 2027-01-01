//! D-651. Public choices and joint token events. See
//! docs/rules-notes/d651-tempting-token-offers.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const TOKEN: (&str, &str) = (
    "test_field_rat",
    "Name:Test Field Rat\nManaCost:no cost\nTypes:Creature Rat\nPT:1/1\nColors:white\nOracle:",
);
const FIELD: &str = "Name:Test Open Field\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Draw | SubAbility$ First | SpellDescription$ Text.\n\
SVar:First:DB$ Token | TokenScript$ test_field_rat | TokenOwner$ You | SubAbility$ Ask\n\
SVar:Ask:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatOptionalForEachPlayer$ True | RepeatSubAbility$ Read | SubAbility$ More | RepeatOptionalMessage$ Take the offer? | ChangeZoneTable$ True\n\
SVar:Read:DB$ Draw | Defined$ Player.IsRemembered | SubAbility$ Share\n\
SVar:Share:DB$ Token | TokenOwner$ Player.IsRemembered | TokenScript$ test_field_rat | SubAbility$ Increase\n\
SVar:Increase:DB$ StoreSVar | SVar$ X | Type$ CountSVar | Expression$ X/Plus.1\n\
SVar:More:DB$ Draw | NumCards$ X | SubAbility$ Give\n\
SVar:Give:DB$ Token | TokenScript$ test_field_rat | TokenAmount$ X | TokenOwner$ You | SubAbility$ Reset\n\
SVar:Reset:DB$ StoreSVar | SVar$ X | Type$ Number | Expression$ 0\nSVar:X:Number$0\nOracle:Text.";
const SWARM: &str = "Name:Test Rat Trail\nManaCost:X\nTypes:Sorcery\n\
A:SP$ Token | TokenOwner$ You | TokenAmount$ X | TokenScript$ test_field_rat | SubAbility$ Ask | SpellDescription$ Text.\n\
SVar:Ask:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatOptionalForEachPlayer$ True | RepeatSubAbility$ Share | SubAbility$ Give | ChangeZoneTable$ True\n\
SVar:Share:DB$ Token | TokenOwner$ Player.IsRemembered | TokenAmount$ X | TokenScript$ test_field_rat | SubAbility$ Increase\n\
SVar:Increase:DB$ StoreSVar | SVar$ Y | Type$ CountSVar | Expression$ Y/Plus.1\n\
SVar:Give:DB$ Token | TokenScript$ test_field_rat | TokenAmount$ Z | TokenOwner$ You | SubAbility$ Reset\n\
SVar:Reset:DB$ StoreSVar | SVar$ Y | Type$ Number | Expression$ 0\nSVar:Y:Number$0\nSVar:X:Count$xPaid\nSVar:Z:SVar$X/Times.Y\nOracle:Text.";
const RENT: &str = "Name:Test Rat Rent\nManaCost:1\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Ask | TriggerDescription$ Text.\n\
SVar:Ask:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatOptionalForEachPlayer$ True | RepeatSubAbility$ Share | SubAbility$ Give | ChangeZoneTable$ True\n\
SVar:Share:DB$ Token | TokenOwner$ Player.IsRemembered | TokenScript$ test_field_rat | RememberTokens$ True\n\
SVar:Give:DB$ Token | TokenScript$ test_field_rat | TokenAmount$ X | SubAbility$ Reset\n\
SVar:Reset:DB$ Cleanup | ClearRemembered$ True\nSVar:X:PlayerCountRememberedOwner$Amount\nOracle:Text.";
const STOP: &str = "Name:Test Barren Pages\nManaCost:0\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Rat Twin\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Edit | Description$ Text.\nSVar:Edit:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[FIELD, SWARM, RENT, STOP, DOUBLE], &[TOKEN]),
        651,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Island", 12);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
    sc
}
fn answer(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), p);
    s.pick("offer", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::MayChosen{player,yes:y,..} if *player==p && *y==yes))
    );
}
fn rats(s: &Script) -> [usize; 4] {
    [A, B, C, D].map(|p| {
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).owner == p && s.st.object(id).is_token)
            .count()
    })
}
fn draws(s: &Script) -> [u32; 4] {
    [A, B, C, D].map(|p| s.st.player(p).drawn_this_turn)
}
#[test]
fn initial_draw_and_creation_then_public_choices_before_a_shared_event() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Open Field");
    let mut s = Script::new(sc.build());
    s.cast("Test Open Field").pass_all();
    assert_eq!(draws(&s), [1, 0, 0, 0]);
    assert_eq!(rats(&s), [1, 0, 0, 0]);
    answer(&mut s, B, true);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        answer(g, C, false);
        assert_eq!(draws(g), [1, 0, 0, 0]);
        assert_eq!(rats(g), [1, 0, 0, 0]);
        answer(g, D, true);
        assert_eq!(draws(g), [3, 1, 0, 1]);
        assert_eq!(rats(g), [3, 1, 0, 1]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn mana_value_x_is_not_the_number_of_acceptances() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Rat Trail");
    let mut s = Script::new(sc.build());
    s.cast("Test Rat Trail").x(3).pay().pass_all();
    assert_eq!(rats(&s), [3, 0, 0, 0]);
    answer(&mut s, B, false);
    answer(&mut s, C, true);
    answer(&mut s, D, true);
    assert_eq!(rats(&s), [9, 0, 3, 3]);
    assert_eq!(draws(&s), [0; 4]);
}
#[test]
fn upkeep_reward_counts_opponents_even_when_their_token_count_is_doubled() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Rat Rent");
    sc.card(C, Battlefield, "Test Rat Twin");
    sc.turn(D, Step::End);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    answer(&mut s, B, true);
    answer(&mut s, C, true);
    assert_eq!(rats(&s), [0; 4]);
    answer(&mut s, D, false);
    assert_eq!(rats(&s), [2, 1, 2, 0]);
}
#[test]
fn a_prohibited_draw_cannot_be_chosen_but_the_initial_token_still_exists() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Open Field");
    sc.card(B, Battlefield, "Test Barren Pages");
    let mut s = Script::new(sc.build());
    s.cast("Test Open Field").pass_all();
    assert_eq!(rats(&s), [1, 0, 0, 0]);
    assert_eq!(draws(&s), [0; 4]);
    assert!(s.st.stack.is_empty());
}
#[test]
fn the_optional_repeat_checks_the_full_ability_in_any_field_order() {
    let reordered = RENT.replace(
        "DB$ RepeatEach | RepeatPlayers$ Opponent",
        "RepeatPlayers$ Opponent | DB$ RepeatEach",
    );
    assert_ne!(reordered, RENT);
    let blocked = forge_test_blockers_with_tokens(&reordered, &[TOKEN]);
    assert!(blocked.is_empty(), "{blocked:?}");
    let malformed = reordered.replace("RememberTokens$ True", "RememberTokens$ False");
    assert!(!forge_test_blockers_with_tokens(&malformed, &[TOKEN]).is_empty());
}

#[test]
fn reject_inconsistent_rewards_or_counters() {
    for good in [FIELD, SWARM, RENT] {
        let blocked = forge_test_blockers_with_tokens(good, &[TOKEN]);
        assert!(blocked.is_empty(), "{blocked:?}");
    }
    for bad in [
        FIELD.replace("X/Plus.1", "X/Plus.2"),
        FIELD.replace("NumCards$ X", "NumCards$ 1"),
        SWARM.replace("Times.Y", "Plus.Y"),
        SWARM.replace("Number$0", "Number$1"),
        RENT.replace("RememberTokens$ True", "RememberTokens$ False"),
        RENT.replace("PlayerCountRememberedOwner", "Remembered"),
    ] {
        assert!(
            !forge_test_blockers_with_tokens(&bad, &[TOKEN]).is_empty(),
            "{bad}"
        );
    }
}
