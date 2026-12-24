//! The few libusb calls the tools make, behind traits so that the tests can put a made-up camera there.
use crate::error::{Error, Result};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub address: u8,
    pub attributes: u8,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    pub number: u8,
    /// Class, subclass, protocol.
    pub class: (u8, u8, u8),
    pub endpoints: Vec<Endpoint>,
}

pub trait Bus {
    fn devices(&self) -> Result<Vec<Box<dyn Device>>>;
}
pub trait Device {
    /// Vendor and product.
    fn id(&self) -> (u16, u16);
    /// The product string's index, from the device descriptor.
    fn product_index(&self) -> u8;
    /// Every setting of every interface of the configuration with this value.
    fn interfaces(&self, configuration: u8) -> Result<Vec<Interface>>;
    fn open(&self) -> Result<Box<dyn Handle>>;
}
/// An open device; dropping it closes it. Timeouts are in milliseconds.
pub trait Handle {
    fn configuration(&self) -> Result<u8>;
    fn kernel_driver_active(&self, interface: u8) -> Result<bool>;
    fn detach_kernel_driver(&self, interface: u8) -> Result<()>;
    fn claim(&self, interface: u8) -> Result<()>;
    fn release(&self, interface: u8) -> Result<()>;
    fn control_in(&self, kind: u8, request: u8, value: u16, index: u16, length: usize, timeout: u32) -> Result<Vec<u8>>;
    fn control_out(&self, kind: u8, request: u8, value: u16, index: u16, data: &[u8], timeout: u32) -> Result<usize>;
    fn bulk_in(&self, endpoint: u8, length: usize, timeout: u32) -> Result<Vec<u8>>;
    fn bulk_out(&self, endpoint: u8, data: &[u8], timeout: u32) -> Result<usize>;
}

/// For the standard requests, which have no reason to take longer.
const STANDARD_TIMEOUT: u32 = 1000;

pub fn descriptor(handle: &dyn Handle, kind: u8, index: u8, language: u16, length: usize) -> Result<Vec<u8>> {
    handle.control_in(0x80, 6, (kind as u16) << 8 | index as u16, language, length, STANDARD_TIMEOUT)
}

/// The string `index` in the device's first language; `language` keeps that one from one call to the next.
pub fn string(handle: &dyn Handle, index: u8, language: &mut Option<u16>) -> Result<String> {
    let id = match *language {
        Some(id) => id,
        None => {
            let list = descriptor(handle, 3, 0, 0, 254).unwrap_or_default();
            if list.len() < 4 || list[0] < 4 || list[0] & 1 != 0 {
                return Err(Error::new("the device has no language list for its strings"));
            }
            *language.insert(u16::from_le_bytes([list[2], list[3]]))
        }
    };
    let text = descriptor(handle, 3, index, id, 254)?;
    let end = text.first().map_or(0, |&n| (n & 0xfe) as usize).min(text.len());
    let units: Vec<u16> = text.get(2..end).unwrap_or_default().chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16(&units).map_err(|_| Error::new("a string of the device is not UTF-16"))
}

// ---------------------------------------------------------------- the real one

impl From<rusb::Error> for Error {
    fn from(error: rusb::Error) -> Error {
        Error::usb(error.to_string())
    }
}

/// Clones share one libusb session, which a program keeps for as long as it runs.
#[derive(Clone)]
pub struct LibUsb(rusb::Context);
impl LibUsb {
    pub fn new() -> Result<LibUsb> {
        Ok(LibUsb(rusb::Context::new()?))
    }
}
struct RealDevice(rusb::Device<rusb::Context>, rusb::DeviceDescriptor);
struct RealHandle(rusb::DeviceHandle<rusb::Context>);

impl Bus for LibUsb {
    fn devices(&self) -> Result<Vec<Box<dyn Device>>> {
        use rusb::UsbContext;
        let mut found: Vec<Box<dyn Device>> = Vec::new();
        for device in self.0.devices()?.iter() {
            let descriptor = device.device_descriptor()?;
            found.push(Box::new(RealDevice(device, descriptor)));
        }
        Ok(found)
    }
}
impl Device for RealDevice {
    fn id(&self) -> (u16, u16) {
        (self.1.vendor_id(), self.1.product_id())
    }
    fn product_index(&self) -> u8 {
        self.1.product_string_index().unwrap_or(0)
    }
    fn interfaces(&self, configuration: u8) -> Result<Vec<Interface>> {
        for index in 0..self.1.num_configurations() {
            let config = self.0.config_descriptor(index)?;
            if config.number() == configuration {
                let settings = config.interfaces().flat_map(|i| i.descriptors().collect::<Vec<_>>());
                return Ok(settings
                    .map(|s| Interface {
                        number: s.interface_number(),
                        class: (s.class_code(), s.sub_class_code(), s.protocol_code()),
                        endpoints: s
                            .endpoint_descriptors()
                            .map(|e| Endpoint { address: e.address(), attributes: e.transfer_type() as u8 })
                            .collect(),
                    })
                    .collect());
            }
        }
        Err(Error::usb("Configuration not set"))
    }
    fn open(&self) -> Result<Box<dyn Handle>> {
        Ok(Box::new(RealHandle(self.0.open()?)))
    }
}
fn ms(timeout: u32) -> Duration {
    Duration::from_millis(timeout as u64)
}
impl Handle for RealHandle {
    fn configuration(&self) -> Result<u8> {
        Ok(self.0.active_configuration()?)
    }
    fn kernel_driver_active(&self, interface: u8) -> Result<bool> {
        Ok(self.0.kernel_driver_active(interface)?)
    }
    fn detach_kernel_driver(&self, interface: u8) -> Result<()> {
        Ok(self.0.detach_kernel_driver(interface)?)
    }
    fn claim(&self, interface: u8) -> Result<()> {
        Ok(self.0.claim_interface(interface)?)
    }
    fn release(&self, interface: u8) -> Result<()> {
        Ok(self.0.release_interface(interface)?)
    }
    fn control_in(&self, kind: u8, request: u8, value: u16, index: u16, length: usize, timeout: u32) -> Result<Vec<u8>> {
        let mut data = vec![0; length];
        let got = self.0.read_control(kind, request, value, index, &mut data, ms(timeout))?;
        data.truncate(got);
        Ok(data)
    }
    fn control_out(&self, kind: u8, request: u8, value: u16, index: u16, data: &[u8], timeout: u32) -> Result<usize> {
        Ok(self.0.write_control(kind, request, value, index, data, ms(timeout))?)
    }
    fn bulk_in(&self, endpoint: u8, length: usize, timeout: u32) -> Result<Vec<u8>> {
        let mut data = vec![0; length];
        let got = self.0.read_bulk(endpoint, &mut data, ms(timeout))?;
        data.truncate(got);
        Ok(data)
    }
    fn bulk_out(&self, endpoint: u8, data: &[u8], timeout: u32) -> Result<usize> {
        Ok(self.0.write_bulk(endpoint, data, ms(timeout))?)
    }
}
