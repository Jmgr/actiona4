use std::{future::pending, time::Duration};

use action_definition::{
    actions::{
        ActionInstance, And, GenerateNumber, GenerateText, MessageBox, Or,
        WithCommonParameters as _,
    },
    parameters::variable::Variable,
    post_run::PostRun,
    scriptable::Scriptable,
    tree::BranchKind,
};
use actiona_core::runtime::{ExtensionDiscovery, Runtime, RuntimeOptions, RuntimePlatformSetup};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::{Runnable, Waitable};

async fn reply(request: TextGenerationRequest) -> ai::Result<ai::Generation<String>> {
    let metadata = ai::GenerationMetadata {
        provider: ai::Provider::OpenAi,
        model: request.model.clone(),
        response_model: None,
        response_id: Some("resp-123".into()),
        duration: Duration::from_millis(125),
        usage: ai::Usage::new()
            .input_tokens(10)
            .output_tokens(2)
            .total_tokens(12),
    };
    Ok(ai::Generation {
        value: answer(request).await?,
        metadata,
    })
}

async fn answer(request: TextGenerationRequest) -> ai::Result<String> {
    if request.model == "numeric-model" {
        assert!(
            request
                .system_instructions
                .unwrap()
                .starts_with("in metres\n\nReturn only a single finite number.")
        );
        return Ok(format!("  {}\n", request.prompt));
    }
    assert_eq!(request.model, "model");
    assert_eq!(request.system_instructions.as_deref(), Some("brief"));
    assert_eq!(request.temperature, Some(0.5));
    assert_eq!(request.max_output_tokens, Some(50));
    match request.prompt.as_str() {
        "pending" => pending().await,
        "error" => {
            sleep(Duration::from_millis(5)).await;
            Err(ai::Error::Authentication)
        }
        text => Ok(format!("  {text}\n")),
    }
}

fn text(name: &str, expression: &str) -> ActionInstance {
    text_with_metadata(name, expression, "")
}

fn text_with_metadata(name: &str, expression: &str, metadata: &str) -> ActionInstance {
    ActionInstance::GenerateText(
        GenerateText {
            result: Variable::new(name).into(),
            metadata: Variable::new(metadata).into(),
            model: Scriptable::new_static(Some(" model ".to_owned())).into(),
            prompt: Scriptable::new_script(expression).into(),
            system_instructions: Scriptable::new_static(Some("brief".to_owned())).into(),
            temperature: Scriptable::new_script("0.5").into(),
            max_output_tokens: Scriptable::new_static(Some(50)).into(),
            ..Default::default()
        }
        .into(),
    )
}

fn number(expression: &str) -> ActionInstance {
    ActionInstance::GenerateNumber(
        GenerateNumber {
            metadata: Variable::new("numberInfo").into(),
            model: Scriptable::new_static(Some("numeric-model".to_owned())).into(),
            prompt: Scriptable::new_script(expression).into(),
            system_instructions: Scriptable::new_static(Some("in metres".to_owned())).into(),
            ..Default::default()
        }
        .into(),
    )
}

fn either(inputs: Vec<ActionInstance>) -> ActionInstance {
    ActionInstance::Or(
        Or {
            inputs: inputs.into(),
        }
        .into(),
    )
}

fn both(inputs: Vec<ActionInstance>) -> ActionInstance {
    ActionInstance::And(
        And {
            inputs: inputs.into(),
        }
        .into(),
    )
}

#[tokio::test]
async fn only_successful_wait_groups_publish_their_answers() {
    Runtime::run(
        RuntimePlatformSetup::new(false).unwrap(),
        move |runtime, engine| async move {
            let token = CancellationToken::new();
            let mut context = ExecutionContext::new(token.clone(), runtime, engine.clone());
            ai::MOCK_GENERATION
                .scope(|_, request, progress| { assert!(progress.is_none()); Box::pin(reply(request)) }, async {
                    context.set_variable("task", "hello").await.unwrap();
                    text_with_metadata("answer", "vars.task", "info").run(&mut context).await.unwrap();
                    assert_eq!(
                        engine.eval_async::<String>("vars.answer").await.unwrap(),
                        "  hello\n"
                    );

                    assert!(engine.eval_async::<bool>(r#"
                        vars.info.model === "model" && vars.info.provider === AiProvider.OpenAI &&
                        vars.info.usage.totalTokens === 12 && !("value" in vars.info) &&
                        !("estimatedCostUsd" in vars.info.usage)
                    "#).await.unwrap());

                    let message = MessageBox {
                        text: Scriptable::new_script("vars.number").into(),
                        ..Default::default()
                    };
                    number("'-2.5'").run(&mut context).await.unwrap();
                    assert_eq!(message.text.resolve(&context).await.unwrap(), "-2.5");
                    assert!(
                        engine
                            .eval_async::<bool>(r#"vars.number + 3 === 0.5 && vars.numberInfo.model === "numeric-model" &&
                                vars.numberInfo.responseId === "resp-123" && vars.numberInfo.usage.inputTokens === 10"#)
                            .await
                            .unwrap()
                    );
                    let malformed = both(vec![text_with_metadata("answer", "'lost'", "lostInfo"), number("'private 42 m'")]);
                    let error = malformed.run(&mut context).await.unwrap_err();
                    assert!(matches!(
                        error.kind,
                        RunErrorKind::Ai(ai::Error::InvalidGeneratedNumber)
                    ));
                    assert!(!error.to_string().contains("private"));
                    assert!(
                        engine
                            .eval_async::<bool>("vars.number === -2.5")
                            .await
                            .unwrap()
                    );

                    let loser = both(vec![text_with_metadata("answer", "'lost'", "lostInfo"), text("other", "'pending'")]);
                    let winner = both(vec![
                        text("a", "'A'"),
                        either(vec![text("b", "'pending'"), text("b", "'B'")]),
                        either(vec![number("'invalid'"), number("'3e2'")]),
                    ]);
                    let branch = either(vec![loser, winner]).run(&mut context).await.unwrap();
                    assert_eq!(branch, PostRun::Branch(BranchKind::Named("1".to_owned())));
                    assert!(
                        engine
                            .eval_async::<bool>("vars.number === 300")
                            .await
                            .unwrap()
                    );
                    assert_eq!(message.text.resolve(&context).await.unwrap(), "300");
                    assert_eq!(
                        engine
                            .eval_async::<String>("vars.a + vars.b")
                            .await
                            .unwrap(),
                        "  A\n  B\n"
                    );

                    let failed = both(vec![text_with_metadata("answer", "'partial'", "partialInfo"), text("other", "'error'")]);
                    assert!(matches!(
                        failed.run(&mut context).await.unwrap_err().kind,
                        RunErrorKind::Ai(ai::Error::Authentication)
                    ));

                    assert!(engine.eval_async::<bool>(r#"
                        !("partialInfo" in vars) && !("lostInfo" in vars) && !("" in vars)
                    "#).await.unwrap());
                    for conflicting in [
                        text_with_metadata("info", "'pending'", "info"),
                        both(vec![text("numberInfo", "'pending'"), number("'42'")]),
                    ] {
                        assert!(matches!(conflicting.prepare(&context).await, Err(RunError {
                            kind: RunErrorKind::DuplicateWaitResult(_), ..
                        })));
                    }

                    let duplicate = both(vec![
                        text("number", "'pending'"),
                        either(vec![number("'42'")]),
                    ]);
                    assert!(matches!(
                        duplicate.prepare(&context).await,
                        Err(RunError {
                            kind: RunErrorKind::DuplicateWaitResult(_),
                            ..
                        })
                    ));

                    let mut slow = text("answer", "'pending'");
                    slow.set_timeout(Some(Duration::from_millis(2).into()));
                    assert!(matches!(
                        both(vec![slow]).run(&mut context).await.unwrap_err().kind,
                        RunErrorKind::InputTimeout
                    ));

                    token.cancel();
                    assert!(
                        text("answer", "'cancelled'")
                            .run(&mut context)
                            .await
                            .unwrap_err()
                            .is_cancelled()
                    );
                    assert_eq!(
                        engine.eval_async::<String>("vars.answer").await.unwrap(),
                        "  hello\n"
                    );
                })
                .await;
            Ok(())
        },
        RuntimeOptions {
            install_ctrl_c_handler: false,
            show_tray_icon: false,
            discover_extensions: ExtensionDiscovery::None,
            ..Default::default()
        },
    )
    .await
    .unwrap();
}
