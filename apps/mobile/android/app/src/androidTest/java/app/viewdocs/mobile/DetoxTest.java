package app.viewdocs.mobile;

import androidx.test.filters.LargeTest;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.rule.ActivityTestRule;

import com.wix.detox.Detox;
import com.wix.detox.config.DetoxConfig;

import org.junit.Rule;
import org.junit.Test;
import org.junit.runner.RunWith;

/**
 * Entry point of the Detox end-to-end run on Android (apps/mobile/e2e). It holds no test of its own: `Detox.runTests` keeps this
 * instrumentation alive while the Jest specs drive the app over the Detox connection.
 */
@RunWith(AndroidJUnit4.class)
@LargeTest
public class DetoxTest {
    // Do not launch the activity by itself: Detox launches it when a spec calls `device.launchApp`, so each spec controls its
    // own launch arguments (language, permissions, fresh install).
    @Rule
    public ActivityTestRule<MainActivity> mActivityRule = new ActivityTestRule<>(MainActivity.class, false, false);

    @Test
    public void runDetoxTests() {
        DetoxConfig detoxConfig = new DetoxConfig();
        // The engine runs time-sliced on the UI's JavaScript thread, and Detox waits for that thread to go idle after every tap. Opening
        // the 200,000-row fixture keeps it busy for over a minute in a debug build (unoptimised JS) on an emulator, which the 60 s
        // default-style limit cut off (F-MOB-38). A debug build gets generous limits; a release build is much faster.
        detoxConfig.idlePolicyConfig.masterTimeoutSec = (BuildConfig.DEBUG ? 300 : 90);
        detoxConfig.idlePolicyConfig.idleResourceTimeoutSec = (BuildConfig.DEBUG ? 240 : 60);
        // The React context loads the JS bundle from Metro in a debug build, which is slower than a release bundle.
        detoxConfig.rnContextLoadTimeoutSec = (BuildConfig.DEBUG ? 180 : 60);

        Detox.runTests(mActivityRule, detoxConfig);
    }
}
