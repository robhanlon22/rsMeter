// NSBundle's classNamed: requires a class defined in the AU's own image.
// ARC balances the retained Rust view and returns it autoreleased to the host.
#import <AppKit/NSView.h>
#import <AudioToolbox/AUCocoaUIView.h>

extern NSView *rsMeterCreateCocoaView(AudioUnit unit, NSSize preferredSize) NS_RETURNS_RETAINED;

@interface RSMeterCocoaFactory : NSObject <AUCocoaUIBase>
@end

@implementation RSMeterCocoaFactory
- (unsigned)interfaceVersion { return 0; }
- (NSString *)description { return @"rsMeter"; }

- (NSView *)uiViewForAudioUnit:(AudioUnit)unit withSize:(NSSize)preferredSize {
    return rsMeterCreateCocoaView(unit, preferredSize);
}
@end
