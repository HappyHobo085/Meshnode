import org.gradle.api.tasks.testing.logging.TestExceptionFormat
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    kotlin("jvm") version "2.2.10"
}

repositories {
    mavenCentral()
}

sourceSets {
    main {
        kotlin.srcDir("../kotlin")
        kotlin.srcDir("../android")
    }
}

java {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_11)
    }
}

dependencies {
    implementation("net.java.dev.jna:jna:5.14.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.10.2")
    testImplementation(kotlin("test"))
}

tasks.jar {
    archiveFileName.set("classes.jar")
}

val nativeDir: String =
    providers.gradleProperty("nativeDir").orNull
        ?: System.getenv("CARGO_TARGET_DIR")?.let { "$it/debug" }
        ?: rootDir.resolve("../../../target/debug").canonicalPath

tasks.test {
    useJUnitPlatform()
    systemProperty("jna.library.path", nativeDir)
    outputs.upToDateWhen { false }
    testLogging {
        events("passed", "skipped", "failed")
        exceptionFormat = TestExceptionFormat.FULL
        showStandardStreams = true
    }
}
