/* A macOS kernel extension for one job: when the Vision Print Camera 211646 is plugged in as a webcam (USB 1908:3282, no memory card),
 * give macOS a configuration descriptor that also declares endpoint 1, which the camera's firmware serves without saying so
 * (re/usb-entry.md). Then it steps aside: probe() returns NULL, so nothing of it stays attached and Apple's drivers take the
 * device as usual.
 *
 * It uses IOUSBHostDevice::cacheDescriptor(), public and documented in Apple's IOKit/usb/IOUSBHostDevice.h: a descriptor stored there
 * replaces the one read from the device. It does nothing unless the descriptor is byte for byte the one of this camera.
 *
 * No IOMatchCategory in Info.plist, on purpose: IOKit probes every candidate of a category before it starts the winner, so the
 * replacement is in place before Apple's composite driver selects the configuration. */
#include <IOKit/IOLib.h>
#include <IOKit/IOService.h>
#include <IOKit/usb/IOUSBHostDevice.h>
#include "descriptor.h"

class VPCCameraEndpoint : public IOService {
    OSDeclareDefaultStructors(VPCCameraEndpoint)
public:
    virtual IOService *probe(IOService *provider, SInt32 *score) override;
};
OSDefineMetaClassAndStructors(VPCCameraEndpoint, IOService)

IOService *VPCCameraEndpoint::probe(IOService *provider, SInt32 *score) {
    (void)score;
    IOUSBHostDevice *device = OSDynamicCast(IOUSBHostDevice, provider);
    if (!device) return NULL;
    const StandardUSB::ConfigurationDescriptor *now = device->getConfigurationDescriptor((uint8_t)0);
    if (!now || USBToHost16(now->wTotalLength) != sizeof kStockConfiguration || memcmp(now, kStockConfiguration, sizeof kStockConfiguration) != 0) {
        IOLog("VPCCameraEndpoint: not the descriptor of this camera (or already replaced), left alone\n");
        return NULL;
    }
    IOReturn r = device->cacheDescriptor(reinterpret_cast<const StandardUSB::Descriptor *>(kPatchedConfiguration), sizeof kPatchedConfiguration);
    IOLog("VPCCameraEndpoint: endpoint 1 declared (0x%x)\n", r);
    return NULL;
}
