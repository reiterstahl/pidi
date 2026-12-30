plugins { id("com.android.application") }

// Las bibliotecas las deja `tools/compilar-android.sh`: `arm64-v8a` para teléfonos, `x86_64` para el emulador.
val abis = (project.findProperty("abis") as String? ?: "arm64-v8a").split(",")

android {
    namespace = "com.centeran.pidi"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        applicationId = "com.centeran.pidi"
        minSdk = 29
        targetSdk = 36
        versionCode = 5
        versionName = "0.5.0"
        testInstrumentationRunner = "com.centeran.pidi.Pruebas"
        ndk { abiFilters += abis }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // Es la llave de pruebas de este equipo: la de verdad se crea antes de publicar.
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { buildConfig = true }
    sourceSets["main"].jniLibs.directories.add("../build/nativo")
    sourceSets["main"].assets.directories.add("../build/activos")
    // Los mismos documentos con los que se prueba en los otros sistemas.
    sourceSets["androidTest"].assets.directories.add("../../muestras")
    lint {
        warningsAsErrors = true
        // Las versiones se suben a propósito; las pantallas se arman desde Kotlin, sin el editor visual; y el
        // paquete para teléfonos lleva solo lo de ellos.
        disable += listOf(
            "GradleDependency", "AndroidGradlePluginVersion", "OldTargetApi", "ViewConstructor", "ChromeOsAbiSupport",
        )
    }
}
