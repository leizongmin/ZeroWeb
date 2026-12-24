// part58-webxr-idl-relink.js — post-part18 interface chain relink for WebXR globals.
// part18's microtask wrapper replaces interface constructor globals; run after it to
// keep WebXR constructor [[Prototype]] chains and prototype chains aligned.
(function () {
  'use strict';
  if (typeof queueMicrotask !== 'function') return;
  queueMicrotask(function () {
    var chains = [
      ['XRSystem', 'EventTarget'],
      ['XRSession', 'EventTarget'],
      ['XRSpace', 'EventTarget'],
      ['XRReferenceSpace', 'XRSpace'],
      ['XRBoundedReferenceSpace', 'XRReferenceSpace'],
      ['XRLayer', 'EventTarget'],
      ['XRWebGLLayer', 'XRLayer'],
      ['XRCompositionLayer', 'XRLayer'],
      ['XRProjectionLayer', 'XRCompositionLayer'],
      ['XRQuadLayer', 'XRCompositionLayer'],
      ['XRCylinderLayer', 'XRCompositionLayer'],
      ['XREquirectLayer', 'XRCompositionLayer'],
      ['XRECubeLayer', 'XRCompositionLayer'],
      ['XRSessionEvent', 'Event'],
      ['XRInputSourceEvent', 'Event'],
      ['XRInputSourcesChangeEvent', 'Event'],
      ['XRReferenceSpaceEvent', 'Event'],
      ['XRVisibilityMaskChangeEvent', 'Event'],
      ['XRLayerEvent', 'Event'],
      ['XRLightProbe', 'EventTarget'],
      ['XRJointSpace', 'XRSpace'],
      ['XRJointPose', 'XRPose'],
      ['XRPermissionStatus', 'PermissionStatus']
    ];
    for (var i = 0; i < chains.length; i++) {
      var child = globalThis[chains[i][0]];
      var parent = globalThis[chains[i][1]];
      if (typeof child !== 'function' || typeof parent !== 'function') continue;
      try {
        if (Object.getPrototypeOf(child) !== parent) Object.setPrototypeOf(child, parent);
      } catch (_e1) {}
      try {
        if (child.prototype && parent.prototype && Object.getPrototypeOf(child.prototype) !== parent.prototype) {
          Object.setPrototypeOf(child.prototype, parent.prototype);
        }
      } catch (_e2) {}
    }
  });
})();
