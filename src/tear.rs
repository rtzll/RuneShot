//! Run the production commands inside libtest, without a desktop session.
//! The CLI owns generation, shrinking and replay. No host code ships in the app.
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::marker::PhantomData;
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Test, TestInfo, World};

mod editor;
mod lifecycle;
mod privacy;

pub(crate) trait Scenario: Send + Sized + 'static {
    const ID: &'static str;
    type Action: Serialize + DeserializeOwned + Send;

    fn start() -> Self;
    fn choices(&self) -> Vec<Choice<Self::Action>>;
    fn step(&mut self, action: Self::Action) -> Result<(), Failure>;
    fn check(&self) -> Result<(), Failure>;
    fn snapshot(&self) -> Value;
}

struct Model<S>(PhantomData<fn() -> S>);

impl<S: Scenario> Host for Model<S> {
    type App = S;
    type Action = S::Action;
    type Reply = ();
    type Snap = Value;

    fn open(&self, _: &HostCtx) -> Result<S, Failure> {
        Ok(S::start())
    }
    fn act(&self, app: &mut S, action: S::Action, _: &HostCtx) -> Result<(), Failure> {
        app.step(action)
    }
    fn observe(&self, app: &S, _: &HostCtx) -> Option<Value> {
        Some(app.snapshot())
    }
}

impl<S: Scenario> Test for Model<S> {
    type State = ();
    type Action = S::Action;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: S::ID.into(),
            max_steps: Some(40),
            ..TestInfo::default()
        }
    }
    fn hosts(&self) -> Hosts {
        Hosts::new().host(S::ID, Model::<S>(PhantomData))
    }
    fn state(&self) {}
    fn choices(&self, world: &World<'_, ()>) -> Vec<Choice<S::Action>> {
        world.app::<S>(S::ID).choices()
    }
    fn act(&self, world: &mut World<'_, ()>, action: S::Action) -> Result<(), Failure> {
        world.send(S::ID, action);
        Ok(())
    }
    fn check(&self, world: &World<'_, ()>) -> Result<(), Failure> {
        world.app::<S>(S::ID).check()
    }
}

#[test]
#[ignore = "Tear protocol host, run scripts/tear.sh"]
fn serve() {
    // The local render suite runs every ignored test without a Tear channel.
    if std::env::var_os("TEAR_CHANNEL_FDS").is_none()
        && std::env::var_os("TEAR_CHANNEL_ADDR").is_none()
    {
        return;
    }
    tear_host::serve_tests(vec![
        Box::new(Model::<crate::desktop::tear::Stack>(PhantomData)),
        Box::new(Model::<editor::Editor>(PhantomData)),
    ])
    .unwrap();
}
