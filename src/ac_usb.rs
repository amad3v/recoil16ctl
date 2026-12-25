//! What the laptop does with external power while it is off: boot when the
//! charger is connected, or keep the USB ports powered (uniwill-laptop
//! attributes, recoil16 1.6.0 or newer).

use anyhow::{Context, Result, bail};

use crate::{
  locks::{OnOff, read_switch, write_switch},
  sys::Sys,
};

const DEVICE: &str = "/sys/bus/platform/devices/INOU0000:00";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
  /// Turn on when the charger is connected.
  AcAutoBoot,
  /// Keep the USB ports powered while off or hibernating.
  UsbPowershare,
}

impl Feature {
  fn attr(self) -> String {
    let name = match self {
      Self::AcAutoBoot => "ac_auto_boot",
      Self::UsbPowershare => "usb_powershare_high",
    };
    format!("{DEVICE}/{name}")
  }

  fn command(self) -> &'static str {
    match self {
      Self::AcAutoBoot => "ac-auto-boot",
      Self::UsbPowershare => "usb-powershare",
    }
  }

  fn other(self) -> Self {
    match self {
      Self::AcAutoBoot => Self::UsbPowershare,
      Self::UsbPowershare => Self::AcAutoBoot,
    }
  }
}

/// The current state; `None` if the loaded driver doesn't have the feature.
pub fn get_opt(sys: &Sys, feature: Feature) -> Result<Option<OnOff>> {
  if sys.read_opt(&feature.attr())?.is_none() {
    return Ok(None);
  }
  read_switch(sys, &feature.attr()).map(Some)
}

pub fn get(sys: &Sys, feature: Feature) -> Result<OnOff> {
  read_switch(sys, &feature.attr())
    .with_context(|| format!("{} needs recoil16 1.6.0 or newer", feature.command()))
}

/// Switch `feature`. The kernel documents having both on as unsupported, so
/// turning one on is refused while the other is on.
pub fn set(sys: &Sys, feature: Feature, state: OnOff) -> Result<()> {
  get(sys, feature)?;
  let other = feature.other();
  if state == OnOff::On && get(sys, other)? == OnOff::On {
    bail!(
      "{} is on, and the two can't be on together (first run: sudo recoil16ctl {} off)",
      other.command(),
      other.command()
    );
  }
  write_switch(sys, &feature.attr(), state)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::sys::testutil::{put, tempdir};

  fn fake(ac: &str, usb: &str) -> Sys {
    let root = tempdir();
    put(&root, &Feature::AcAutoBoot.attr(), ac);
    put(&root, &Feature::UsbPowershare.attr(), usb);
    Sys::with_root(&root)
  }

  #[test]
  fn turns_each_on_and_off() {
    for feature in [Feature::AcAutoBoot, Feature::UsbPowershare] {
      let sys = fake("0\n", "0\n");
      set(&sys, feature, OnOff::On).unwrap();
      assert_eq!(get(&sys, feature).unwrap(), OnOff::On);
      assert_eq!(get(&sys, feature.other()).unwrap(), OnOff::Off);
      set(&sys, feature, OnOff::Off).unwrap();
      assert_eq!(get(&sys, feature).unwrap(), OnOff::Off);
    }
  }

  #[test]
  fn refuses_to_turn_both_on() {
    let sys = fake("1\n", "0\n");
    let err = set(&sys, Feature::UsbPowershare, OnOff::On).unwrap_err();
    assert!(err.to_string().contains("ac-auto-boot off"), "{err}");
    assert_eq!(get(&sys, Feature::UsbPowershare).unwrap(), OnOff::Off);
  }

  #[test]
  fn turning_off_works_when_both_are_on() {
    let sys = fake("1\n", "1\n");
    set(&sys, Feature::AcAutoBoot, OnOff::Off).unwrap();
    assert_eq!(get(&sys, Feature::AcAutoBoot).unwrap(), OnOff::Off);
  }

  #[test]
  fn older_driver_is_named_in_the_error() {
    let sys = Sys::with_root(tempdir());
    assert_eq!(get_opt(&sys, Feature::AcAutoBoot).unwrap(), None);
    let err = set(&sys, Feature::AcAutoBoot, OnOff::On).unwrap_err();
    assert!(err.to_string().contains("recoil16 1.6.0"), "{err}");
  }
}
