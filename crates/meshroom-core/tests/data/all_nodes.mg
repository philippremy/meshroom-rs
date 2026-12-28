{
    "header": {
        "releaseVersion": "2026.1.0+develop",
        "fileVersion": "2.2"
    },
    "nodeDescriptions": {},
    "graph": {
        "AddPoseNoise_1": {
            "nodeType": "AddPoseNoise",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8f48e7de3f6af9df1422e5c0fc3e935b19440bc5",
            "inputs": {
                "input": "",
                "positionNoise": 0.0,
                "rotationNoise": 0.0,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmFiltered.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "AddPoseNoise_2": {
            "nodeType": "AddPoseNoise",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "6d05c4de1dfd6fa84546627ac5ceec0914c3d090",
            "inputs": {
                "input": "rel/\u00e91.json",
                "positionNoise": 2.5,
                "rotationNoise": 1e+16,
                "randomSeed": 8,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmFiltered.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "AddPoseNoise_3": {
            "nodeType": "AddPoseNoise",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8f48e7de3f6af9df1422e5c0fc3e935b19440bc5",
            "inputs": {
                "input": "",
                "positionNoise": 0.0,
                "rotationNoise": 0.0,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmFiltered.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "ApplyCalibration_1": {
            "nodeType": "ApplyCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3c28511869aa3a5afa59d5bb576c7d39d2039322",
            "inputs": {
                "input": "",
                "calibration": "",
                "useJson": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "ApplyCalibration_2": {
            "nodeType": "ApplyCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1af381bf1d59458d0068adb33f0d205328e6e243",
            "inputs": {
                "input": "rel/\u00e91.json",
                "calibration": "",
                "useJson": true,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "ApplyCalibration_3": {
            "nodeType": "ApplyCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3c28511869aa3a5afa59d5bb576c7d39d2039322",
            "inputs": {
                "input": "",
                "calibration": "",
                "useJson": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "CameraInit_1": {
            "nodeType": "CameraInit",
            "version": "13.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "feabf329f5e341de57b202ba4373ead84fcb6bc3",
            "inputs": {
                "viewpoints": [],
                "intrinsics": [],
                "sensorDatabase": "${ALICEVISION_SENSOR_DB}",
                "lensCorrectionProfileInfo": "${ALICEVISION_LENS_PROFILE_INFO}",
                "lensCorrectionProfileSearchIgnoreCameraModel": true,
                "defaultFieldOfView": 45.0,
                "groupCameraFallback": "folder",
                "rawColorInterpretation": "DCPLinearProcessing",
                "colorProfileDatabase": "${ALICEVISION_COLOR_PROFILE_DB}",
                "errorOnMissingColorProfile": true,
                "viewIdMethod": "metadata",
                "viewIdRegex": ".*?(\\d+)",
                "isSequence": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/cameraInit.sfm"
            }
        },
        "CameraInit_2": {
            "nodeType": "CameraInit",
            "version": "13.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5f45e278c1044b5b6ee4e9217afe12e3e001c2a9",
            "inputs": {
                "viewpoints": [
                    {
                        "viewId": -13,
                        "poseId": -6,
                        "path": "/data/x3",
                        "intrinsicId": 8,
                        "rigId": 15,
                        "subPoseId": 22,
                        "metadata": "it's \"7\""
                    },
                    {
                        "viewId": 36,
                        "poseId": 43,
                        "path": "",
                        "intrinsicId": 57,
                        "rigId": 64,
                        "subPoseId": 71,
                        "metadata": "\u00e9\n14"
                    }
                ],
                "intrinsics": [
                    {
                        "intrinsicId": 85,
                        "useFocalLengthPrior": true,
                        "focalLength": -1.5,
                        "pixelRatio": 18.5,
                        "pixelRatioLocked": false,
                        "scaleLocked": true,
                        "offsetLocked": true,
                        "distortionLocked": true,
                        "type": "equirectangular",
                        "distortionType": "radialk3pt",
                        "width": 155,
                        "height": 162,
                        "sensorWidth": 1e+16,
                        "sensorHeight": 28.5,
                        "serialNumber": "{29",
                        "principalPoint": {
                            "x": 30.5,
                            "y": 0.30000000000000004
                        },
                        "initializationMode": "calibrated",
                        "distortionInitializationMode": "estimated",
                        "distortionParams": [],
                        "undistortionOffset": {
                            "x": 34.5,
                            "y": 2.5e-07
                        },
                        "undistortionParams": [],
                        "locked": true
                    },
                    {
                        "intrinsicId": 239,
                        "useFocalLengthPrior": true,
                        "focalLength": 1e+16,
                        "pixelRatio": 40.5,
                        "pixelRatioLocked": false,
                        "scaleLocked": true,
                        "offsetLocked": true,
                        "distortionLocked": true,
                        "type": "pinhole",
                        "distortionType": "brown",
                        "width": 309,
                        "height": 316,
                        "sensorWidth": 1e-05,
                        "sensorHeight": 50.5,
                        "serialNumber": "",
                        "principalPoint": {
                            "x": 52.5,
                            "y": -1.5
                        },
                        "initializationMode": "unknown",
                        "distortionInitializationMode": "none",
                        "distortionParams": [],
                        "undistortionOffset": {
                            "x": 56.5,
                            "y": 123456.789
                        },
                        "undistortionParams": [],
                        "locked": true
                    }
                ],
                "sensorDatabase": "/data/x59",
                "lensCorrectionProfileInfo": "/data/a b/d60.sfm",
                "lensCorrectionProfileSearchIgnoreCameraModel": false,
                "defaultFieldOfView": 62.5,
                "groupCameraFallback": "global",
                "rawColorInterpretation": "DCPMetadata",
                "colorProfileDatabase": "rel/\u00e965.json",
                "errorOnMissingColorProfile": false,
                "viewIdMethod": "filename",
                "viewIdRegex": "x y 68",
                "isSequence": true,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/cameraInit.sfm"
            }
        },
        "CameraInit_3": {
            "nodeType": "CameraInit",
            "version": "13.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "feabf329f5e341de57b202ba4373ead84fcb6bc3",
            "inputs": {
                "viewpoints": [],
                "intrinsics": [],
                "sensorDatabase": "${ALICEVISION_SENSOR_DB}",
                "lensCorrectionProfileInfo": "${ALICEVISION_LENS_PROFILE_INFO}",
                "lensCorrectionProfileSearchIgnoreCameraModel": true,
                "defaultFieldOfView": 45.0,
                "groupCameraFallback": "folder",
                "rawColorInterpretation": "DCPLinearProcessing",
                "colorProfileDatabase": "${ALICEVISION_COLOR_PROFILE_DB}",
                "errorOnMissingColorProfile": true,
                "viewIdMethod": "metadata",
                "viewIdRegex": ".*?(\\d+)",
                "isSequence": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/cameraInit.sfm"
            }
        },
        "CheckerboardCalibration_1": {
            "nodeType": "CheckerboardCalibration",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a196064dc49d5eeefe92c93e5942919490d32dbb",
            "inputs": {
                "input": "",
                "checkerboards": "",
                "squareSize": 10.0,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "CheckerboardCalibration_2": {
            "nodeType": "CheckerboardCalibration",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b0aca06fe9029cf2b6ea18bb3f9519fc0d915006",
            "inputs": {
                "input": "rel/\u00e91.json",
                "checkerboards": "",
                "squareSize": 1e+16,
                "randomSeed": 8,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "CheckerboardCalibration_3": {
            "nodeType": "CheckerboardCalibration",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "11a760da55d6bbd93c765fdac7d2aa55ed206ad5",
            "inputs": {
                "input": "{AddPoseNoise_2.input}",
                "checkerboards": "{AddPoseNoise_2.output}",
                "squareSize": "{AddPoseNoise_2.positionNoise}",
                "randomSeed": "{AddPoseNoise_2.randomSeed}",
                "verboseLevel": "{AddPoseNoise_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "CheckerboardDetection_1": {
            "nodeType": "CheckerboardDetection",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "f69f39b79dd669bb7e6448ade999616f1f19dc53",
            "inputs": {
                "input": "",
                "useNestedGrids": false,
                "doubleSize": false,
                "ignorePixelAspectRatio": false,
                "useAllSeeds": true,
                "maxLevels": 2,
                "minConsensus": 5,
                "cornerPeakRadius": 7,
                "exportDebugImages": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "checkerLines": "{nodeCacheFolder}/<VIEW_ID>.png"
            }
        },
        "CheckerboardDetection_2": {
            "nodeType": "CheckerboardDetection",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "8797fc8956c996139380b47f7b0a1e5bf4ac9032",
            "inputs": {
                "input": "rel/\u00e91.json",
                "useNestedGrids": true,
                "doubleSize": true,
                "ignorePixelAspectRatio": true,
                "useAllSeeds": false,
                "maxLevels": 22,
                "minConsensus": 29,
                "cornerPeakRadius": 36,
                "exportDebugImages": true,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "checkerLines": "{nodeCacheFolder}/<VIEW_ID>.png"
            }
        },
        "CheckerboardDetection_3": {
            "nodeType": "CheckerboardDetection",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "8b835844243b0691deb40b3dd9f3c83bae1219e6",
            "inputs": {
                "input": "{ApplyCalibration_2.input}",
                "useNestedGrids": "{ApplyCalibration_2.useJson}",
                "doubleSize": "{CameraInit_2.lensCorrectionProfileSearchIgnoreCameraModel}",
                "ignorePixelAspectRatio": "{CameraInit_2.errorOnMissingColorProfile}",
                "useAllSeeds": "{CameraInit_2.isSequence}",
                "maxLevels": "{CheckerboardCalibration_2.randomSeed}",
                "minConsensus": 5,
                "cornerPeakRadius": 7,
                "exportDebugImages": false,
                "verboseLevel": "{ApplyCalibration_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "checkerLines": "{nodeCacheFolder}/<VIEW_ID>.png"
            }
        },
        "ColorCheckerCorrection_1": {
            "nodeType": "ColorCheckerCorrection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5e85ffb1a25b8c2d802599071854cc943bed20c8",
            "inputs": {
                "inputData": "",
                "input": "",
                "correctionMethod": "luminance",
                "useBestColorCheckerOnly": true,
                "keepImageName": true,
                "extension": "exr",
                "storageDataType": "float",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outSfMData": "",
                "output": "{nodeCacheFolder}",
                "outputImages": "{nodeCacheFolder}/*.exr"
            }
        },
        "ColorCheckerCorrection_2": {
            "nodeType": "ColorCheckerCorrection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e9e5948874ff463c864b74912aaac9a03e3bb0a9",
            "inputs": {
                "inputData": "rel/\u00e91.json",
                "input": "",
                "correctionMethod": "bypass",
                "useBestColorCheckerOnly": false,
                "keepImageName": false,
                "extension": "exr",
                "storageDataType": "auto",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outSfMData": "",
                "output": "{nodeCacheFolder}",
                "outputImages": "{nodeCacheFolder}/*.exr"
            }
        },
        "ColorCheckerCorrection_3": {
            "nodeType": "ColorCheckerCorrection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5ffb37fb0cceef25826867016db8cb63208b0e70",
            "inputs": {
                "inputData": "{CameraInit_2.sensorDatabase}",
                "input": "{CameraInit_2.lensCorrectionProfileInfo}",
                "correctionMethod": "{CameraInit_2.groupCameraFallback}",
                "useBestColorCheckerOnly": "{CameraInit_2.lensCorrectionProfileSearchIgnoreCameraModel}",
                "keepImageName": "{CameraInit_2.errorOnMissingColorProfile}",
                "extension": "{CameraInit_2.rawColorInterpretation}",
                "storageDataType": "{CameraInit_2.viewIdMethod}",
                "verboseLevel": "{CameraInit_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outSfMData": "{nodeCacheFolder}/d60.sfm",
                "output": "{nodeCacheFolder}",
                "outputImages": "{nodeCacheFolder}/<VIEW_ID>.DCPMetadata"
            }
        },
        "ColorCheckerDetection_1": {
            "nodeType": "ColorCheckerDetection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "291cb57f6db7e74d984eee427c0a8f5ec3f07133",
            "inputs": {
                "input": "",
                "ccType": "mcc24",
                "modelFolder": "${ALICEVISION_COLORCHARTDETECTION_MODEL_FOLDER}",
                "maxCount": 1,
                "debug": false,
                "processAllImages": true,
                "filter": "*_macbeth.*",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputData": "{nodeCacheFolder}/ccheckers.json"
            }
        },
        "ColorCheckerDetection_2": {
            "nodeType": "ColorCheckerDetection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1016792755a29960ee130096a58f9e2dcf0449e1",
            "inputs": {
                "input": "rel/\u00e91.json",
                "ccType": "Vinyl18",
                "modelFolder": "/data/x3",
                "maxCount": 8,
                "debug": true,
                "processAllImages": false,
                "filter": "/data/x7",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputData": "{nodeCacheFolder}/ccheckers.json"
            }
        },
        "ColorCheckerDetection_3": {
            "nodeType": "ColorCheckerDetection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "71b150c1abfe077eb9dc47e9f59904d78a0404d0",
            "inputs": {
                "input": "{CheckerboardCalibration_2.input}",
                "ccType": "{CheckerboardCalibration_2.verboseLevel}",
                "modelFolder": "{CheckerboardCalibration_2.checkerboards}",
                "maxCount": "{CheckerboardCalibration_2.randomSeed}",
                "debug": "{CheckerboardDetection_2.useNestedGrids}",
                "processAllImages": "{CheckerboardDetection_2.doubleSize}",
                "filter": "{CheckerboardCalibration_2.output}",
                "verboseLevel": "{CheckerboardDetection_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputData": "{nodeCacheFolder}/ccheckers.json"
            }
        },
        "ConvertDistortion_1": {
            "nodeType": "ConvertDistortion",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3658bea636e640923ba7a148a6409da4ffcd35c2",
            "inputs": {
                "input": "",
                "from": "distortion",
                "to": "undistortion",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "ConvertDistortion_2": {
            "nodeType": "ConvertDistortion",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "063bc27732d84532eae6a3a7c1ece4a30056b73a",
            "inputs": {
                "input": "rel/\u00e91.json",
                "from": "distortion",
                "to": "undistortion",
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "ConvertDistortion_3": {
            "nodeType": "ConvertDistortion",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c7eabeb9ec988770f88fd053661767dd26476bc1",
            "inputs": {
                "input": "{CheckerboardDetection_2.input}",
                "from": "{CheckerboardDetection_2.verboseLevel}",
                "to": "{ColorCheckerCorrection_2.correctionMethod}",
                "verboseLevel": "{ColorCheckerCorrection_2.extension}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "ConvertMesh_1": {
            "nodeType": "ConvertMesh",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "857d7be13a2108aee7722986e23f21cd7cb7e19a",
            "inputs": {
                "inputMesh": "",
                "outputMeshFileType": "obj",
                "flipNormals": false,
                "copyTextures": true,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "ConvertMesh_2": {
            "nodeType": "ConvertMesh",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8e91b69dd0f921daaf1251be160ff0895d79e2bb",
            "inputs": {
                "inputMesh": "rel/\u00e91.json",
                "outputMeshFileType": "gltf",
                "flipNormals": true,
                "copyTextures": false,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "ConvertMesh_3": {
            "nodeType": "ConvertMesh",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1c3d77944c7bf7b3eb692b296761a7a6feda8c8c",
            "inputs": {
                "inputMesh": "{ColorCheckerCorrection_2.inputData}",
                "outputMeshFileType": "{ColorCheckerCorrection_2.correctionMethod}",
                "flipNormals": "{ColorCheckerCorrection_2.useBestColorCheckerOnly}",
                "copyTextures": "{ColorCheckerCorrection_2.keepImageName}",
                "verboseLevel": "{ColorCheckerCorrection_2.extension}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "ConvertSfMFormat_1": {
            "nodeType": "ConvertSfMFormat",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8c702f51404b5b00831a595d28d936f72c0e2eba",
            "inputs": {
                "input": "",
                "fileExt": "usda",
                "describerTypes": [
                    "dspsift"
                ],
                "imageWhiteList": [],
                "views": true,
                "intrinsics": true,
                "extrinsics": true,
                "structure": true,
                "observations": true,
                "surveys": true,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.{fileExtValue}"
            }
        },
        "ConvertSfMFormat_2": {
            "nodeType": "ConvertSfMFormat",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "09bc0bbc91757941d173b4237384fff61061a928",
            "inputs": {
                "input": "rel/\u00e91.json",
                "fileExt": "sfm",
                "describerTypes": [],
                "imageWhiteList": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "views": false,
                "intrinsics": false,
                "extrinsics": false,
                "structure": false,
                "observations": false,
                "surveys": false,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.{fileExtValue}"
            }
        },
        "ConvertSfMFormat_3": {
            "nodeType": "ConvertSfMFormat",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "736f6d8cd119e05cceb1d3883079ea6347ccae83",
            "inputs": {
                "input": "{ColorCheckerDetection_2.input}",
                "fileExt": "{ColorCheckerDetection_2.ccType}",
                "describerTypes": [
                    "dspsift"
                ],
                "imageWhiteList": [
                    "{ConvertMesh_2.output}"
                ],
                "views": "{ColorCheckerDetection_2.debug}",
                "intrinsics": "{ColorCheckerDetection_2.processAllImages}",
                "extrinsics": "{ConvertMesh_2.flipNormals}",
                "structure": "{ConvertMesh_2.copyTextures}",
                "observations": true,
                "surveys": true,
                "verboseLevel": "{ColorCheckerDetection_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.{fileExtValue}"
            }
        },
        "DepthMapFilter_1": {
            "nodeType": "DepthMapFilter",
            "version": "4.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 24,
                "size": 0,
                "split": 0
            },
            "uid": "1e9f535d14e6b724a787985a50c698c23cac96e8",
            "inputs": {
                "input": "",
                "depthMapsFolder": "",
                "minViewAngle": 2.0,
                "maxViewAngle": 70.0,
                "nNearestCams": 10,
                "minNumOfConsistentCams": 3,
                "minNumOfConsistentCamsWithLowSimilarity": 4,
                "pixToleranceFactor": 2.0,
                "pixSizeBall": 0,
                "pixSizeBallWithLowSimilarity": 0,
                "computeNormalMaps": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "sim": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr",
                "normal": "{nodeCacheFolder}/<VIEW_ID>_normalMap.exr"
            }
        },
        "DepthMapFilter_2": {
            "nodeType": "DepthMapFilter",
            "version": "4.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 24,
                "size": 0,
                "split": 0
            },
            "uid": "9c147a65f3001eeb3acf8e74da22c9769d333b80",
            "inputs": {
                "input": "rel/\u00e91.json",
                "depthMapsFolder": "",
                "minViewAngle": 1e+16,
                "maxViewAngle": 4.5,
                "nNearestCams": 15,
                "minNumOfConsistentCams": 22,
                "minNumOfConsistentCamsWithLowSimilarity": 29,
                "pixToleranceFactor": 8.5,
                "pixSizeBall": 43,
                "pixSizeBallWithLowSimilarity": 50,
                "computeNormalMaps": true,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "sim": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr",
                "normal": "{nodeCacheFolder}/<VIEW_ID>_normalMap.exr"
            }
        },
        "DepthMapFilter_3": {
            "nodeType": "DepthMapFilter",
            "version": "4.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 24,
                "size": 0,
                "split": 0
            },
            "uid": "4e53e0f3f24fb8ed5cf31a7f184421913d9468a6",
            "inputs": {
                "input": "{ConvertMesh_2.inputMesh}",
                "depthMapsFolder": "{ConvertMesh_2.output}",
                "minViewAngle": "{DepthMap_2.minViewAngle}",
                "maxViewAngle": "{DepthMap_2.maxViewAngle}",
                "nNearestCams": "{DepthMap_2.maxTCams}",
                "minNumOfConsistentCams": "{DepthMap_2.nbGPUs}",
                "minNumOfConsistentCamsWithLowSimilarity": 4,
                "pixToleranceFactor": 2.0,
                "pixSizeBall": 0,
                "pixSizeBallWithLowSimilarity": 0,
                "computeNormalMaps": "{ConvertMesh_2.flipNormals}",
                "verboseLevel": "{ConvertMesh_2.outputMeshFileType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "sim": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr",
                "normal": "{nodeCacheFolder}/<VIEW_ID>_normalMap.exr"
            }
        },
        "DepthMapRendering_1": {
            "nodeType": "DepthMapRendering",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1ba88bd106dd739cc579ebfa7ae76a28a5008b7f",
            "inputs": {
                "input": "",
                "mesh": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "mask": "{nodeCacheFolder}/<VIEW_ID>_mask.exr"
            }
        },
        "DepthMapRendering_2": {
            "nodeType": "DepthMapRendering",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "31e823ff5c4070e3eec04dcc93ca3f76654346a4",
            "inputs": {
                "input": "rel/\u00e91.json",
                "mesh": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "mask": "{nodeCacheFolder}/<VIEW_ID>_mask.exr"
            }
        },
        "DepthMapRendering_3": {
            "nodeType": "DepthMapRendering",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e7947a2d4c4cf6e1655631d1e474865a626b9338",
            "inputs": {
                "input": "{ConvertSfMFormat_2.input}",
                "mesh": "{ConvertSfMFormat_2.output}",
                "verboseLevel": "{ConvertSfMFormat_2.fileExt}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "mask": "{nodeCacheFolder}/<VIEW_ID>_mask.exr"
            }
        },
        "DepthMapTracksInjecting_1": {
            "nodeType": "DepthMapTracksInjecting",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "2e36c740e702982823993bc08304b17337f854de",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "depthSource": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracks.json"
            }
        },
        "DepthMapTracksInjecting_2": {
            "nodeType": "DepthMapTracksInjecting",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "fb4b25637964f45901b619d51fff9efcada54b24",
            "inputs": {
                "input": "rel/\u00e91.json",
                "tracksFilename": "",
                "depthSource": "/data/x3",
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracks.json"
            }
        },
        "DepthMapTracksInjecting_3": {
            "nodeType": "DepthMapTracksInjecting",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "7f089fe8b996283783327d61c632c1bde1e01bd0",
            "inputs": {
                "input": "{DepthMap_2.input}",
                "tracksFilename": "{DepthMap_2.imagesFolder}",
                "depthSource": "{DepthMap_2.output}",
                "verboseLevel": "{DepthMap_2.downscale}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracks.json"
            }
        },
        "DepthMap_1": {
            "nodeType": "DepthMap",
            "version": "5.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 12,
                "size": 0,
                "split": 0
            },
            "uid": "559d1f983de56447bd25095d9ffacadbbdac7712",
            "inputs": {
                "input": "",
                "imagesFolder": "",
                "downscale": 2,
                "minViewAngle": 2.0,
                "maxViewAngle": 70.0,
                "tiling": {
                    "tileBufferWidth": 1024,
                    "tileBufferHeight": 1024,
                    "tilePadding": 64,
                    "autoAdjustSmallImage": true
                },
                "chooseTCamsPerTile": true,
                "maxTCams": 10,
                "sgm": {
                    "sgmScale": 2,
                    "sgmStepXY": 2,
                    "sgmStepZ": -1,
                    "sgmMaxTCamsPerTile": 4,
                    "sgmWSH": 4,
                    "sgmUseSfmSeeds": true,
                    "sgmSeedsRangeInflate": 0.2,
                    "sgmDepthThicknessInflate": 0.0,
                    "sgmMaxSimilarity": 1.0,
                    "sgmGammaC": 5.5,
                    "sgmGammaP": 8.0,
                    "sgmP1": 10.0,
                    "sgmP2Weighting": 100.0,
                    "sgmMaxDepths": 1500,
                    "sgmDepthListPerTile": true,
                    "sgmUseConsistentScale": false
                },
                "refine": {
                    "refineEnabled": true,
                    "refineScale": 1,
                    "refineStepXY": 1,
                    "refineMaxTCamsPerTile": 4,
                    "refineSubsampling": 10,
                    "refineHalfNbDepths": 15,
                    "refineWSH": 3,
                    "refineSigma": 15.0,
                    "refineGammaC": 15.5,
                    "refineGammaP": 8.0,
                    "refineInterpolateMiddleDepth": false,
                    "refineUseConsistentScale": false
                },
                "colorOptimization": {
                    "colorOptimizationEnabled": true,
                    "colorOptimizationNbIterations": 100
                },
                "customPatchPattern": {
                    "sgmUseCustomPatchPattern": false,
                    "refineUseCustomPatchPattern": false,
                    "customPatchPatternSubparts": [],
                    "customPatchPatternGroupSubpartsPerLevel": false
                },
                "intermediateResults": {
                    "exportIntermediateDepthSimMaps": false,
                    "exportIntermediateNormalMaps": false,
                    "exportIntermediateVolumes": false,
                    "exportIntermediateCrossVolumes": false,
                    "exportIntermediateTopographicCutVolumes": false,
                    "exportIntermediateVolume9pCsv": false,
                    "exportTilePattern": false
                },
                "nbGPUs": 0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "sim": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr",
                "tilePattern": "{nodeCacheFolder}/<VIEW_ID>_tilePattern.obj",
                "depthSgm": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgm.exr",
                "depthSgmUpscaled": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgmUpscaled.exr",
                "depthRefined": "{nodeCacheFolder}/<VIEW_ID>_depthMap_refinedFused.exr"
            }
        },
        "DepthMap_2": {
            "nodeType": "DepthMap",
            "version": "5.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 12,
                "size": 0,
                "split": 0
            },
            "uid": "5882a154afd837058877277ee13ec8f2764d9d43",
            "inputs": {
                "input": "rel/\u00e91.json",
                "imagesFolder": "",
                "downscale": 8,
                "minViewAngle": 4.5,
                "maxViewAngle": -1.5,
                "tiling": {
                    "tileBufferWidth": 22,
                    "tileBufferHeight": 29,
                    "tilePadding": 36,
                    "autoAdjustSmallImage": false
                },
                "chooseTCamsPerTile": false,
                "maxTCams": 57,
                "sgm": {
                    "sgmScale": 64,
                    "sgmStepXY": 71,
                    "sgmStepZ": 78,
                    "sgmMaxTCamsPerTile": 85,
                    "sgmWSH": 92,
                    "sgmUseSfmSeeds": false,
                    "sgmSeedsRangeInflate": 18.5,
                    "sgmDepthThicknessInflate": 0.30000000000000004,
                    "sgmMaxSimilarity": 20.5,
                    "sgmGammaC": 123456.789,
                    "sgmGammaP": 22.5,
                    "sgmP1": 2.5e-07,
                    "sgmP2Weighting": 24.5,
                    "sgmMaxDepths": 155,
                    "sgmDepthListPerTile": false,
                    "sgmUseConsistentScale": true
                },
                "refine": {
                    "refineEnabled": false,
                    "refineScale": 183,
                    "refineStepXY": 190,
                    "refineMaxTCamsPerTile": 197,
                    "refineSubsampling": 204,
                    "refineHalfNbDepths": 211,
                    "refineWSH": 218,
                    "refineSigma": 2.5e-07,
                    "refineGammaC": 36.5,
                    "refineGammaP": 1e-05,
                    "refineInterpolateMiddleDepth": true,
                    "refineUseConsistentScale": true
                },
                "colorOptimization": {
                    "colorOptimizationEnabled": false,
                    "colorOptimizationNbIterations": 267
                },
                "customPatchPattern": {
                    "sgmUseCustomPatchPattern": true,
                    "refineUseCustomPatchPattern": true,
                    "customPatchPatternSubparts": [],
                    "customPatchPatternGroupSubpartsPerLevel": true
                },
                "intermediateResults": {
                    "exportIntermediateDepthSimMaps": true,
                    "exportIntermediateNormalMaps": true,
                    "exportIntermediateVolumes": true,
                    "exportIntermediateCrossVolumes": true,
                    "exportIntermediateTopographicCutVolumes": true,
                    "exportIntermediateVolume9pCsv": true,
                    "exportTilePattern": true
                },
                "nbGPUs": 344,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "sim": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr",
                "tilePattern": "{nodeCacheFolder}/<VIEW_ID>_tilePattern.obj",
                "depthSgm": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgm.exr",
                "depthSgmUpscaled": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgmUpscaled.exr",
                "depthRefined": "{nodeCacheFolder}/<VIEW_ID>_depthMap_refinedFused.exr"
            }
        },
        "DepthMap_3": {
            "nodeType": "DepthMap",
            "version": "5.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 12,
                "size": 0,
                "split": 0
            },
            "uid": "87d360b3fe7faa1eac6877c61c090deee6c9e0f3",
            "inputs": {
                "input": "{ConvertDistortion_2.input}",
                "imagesFolder": "{ConvertDistortion_2.output}",
                "downscale": "{ConvertDistortion_2.from}",
                "minViewAngle": 2.0,
                "maxViewAngle": 70.0,
                "tiling": {
                    "tileBufferWidth": 1024,
                    "tileBufferHeight": 1024,
                    "tilePadding": 64,
                    "autoAdjustSmallImage": true
                },
                "chooseTCamsPerTile": "{ConvertMesh_2.flipNormals}",
                "maxTCams": 10,
                "sgm": {
                    "sgmScale": 2,
                    "sgmStepXY": 2,
                    "sgmStepZ": -1,
                    "sgmMaxTCamsPerTile": 4,
                    "sgmWSH": 4,
                    "sgmUseSfmSeeds": true,
                    "sgmSeedsRangeInflate": 0.2,
                    "sgmDepthThicknessInflate": 0.0,
                    "sgmMaxSimilarity": 1.0,
                    "sgmGammaC": 5.5,
                    "sgmGammaP": 8.0,
                    "sgmP1": 10.0,
                    "sgmP2Weighting": 100.0,
                    "sgmMaxDepths": 1500,
                    "sgmDepthListPerTile": true,
                    "sgmUseConsistentScale": false
                },
                "refine": {
                    "refineEnabled": true,
                    "refineScale": 1,
                    "refineStepXY": 1,
                    "refineMaxTCamsPerTile": 4,
                    "refineSubsampling": 10,
                    "refineHalfNbDepths": 15,
                    "refineWSH": 3,
                    "refineSigma": 15.0,
                    "refineGammaC": 15.5,
                    "refineGammaP": 8.0,
                    "refineInterpolateMiddleDepth": false,
                    "refineUseConsistentScale": false
                },
                "colorOptimization": {
                    "colorOptimizationEnabled": true,
                    "colorOptimizationNbIterations": 100
                },
                "customPatchPattern": {
                    "sgmUseCustomPatchPattern": false,
                    "refineUseCustomPatchPattern": false,
                    "customPatchPatternSubparts": [],
                    "customPatchPatternGroupSubpartsPerLevel": false
                },
                "intermediateResults": {
                    "exportIntermediateDepthSimMaps": false,
                    "exportIntermediateNormalMaps": false,
                    "exportIntermediateVolumes": false,
                    "exportIntermediateCrossVolumes": false,
                    "exportIntermediateTopographicCutVolumes": false,
                    "exportIntermediateVolume9pCsv": false,
                    "exportTilePattern": false
                },
                "nbGPUs": 0,
                "verboseLevel": "{ConvertDistortion_2.to}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "sim": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr",
                "tilePattern": "{nodeCacheFolder}/<VIEW_ID>_tilePattern.obj",
                "depthSgm": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgm.exr",
                "depthSgmUpscaled": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgmUpscaled.exr",
                "depthRefined": "{nodeCacheFolder}/<VIEW_ID>_depthMap_refinedFused.exr"
            }
        },
        "DistortionCalibration_1": {
            "nodeType": "DistortionCalibration",
            "version": "6.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ebd932256983c017e046c89c1c8592903421b274",
            "inputs": {
                "input": "",
                "checkerboards": "",
                "undistortionModelName": "3deanamorphic4",
                "bestOnly": false,
                "handleSqueeze": true,
                "isDesqueezed": false,
                "forcedPixelAspectRatio": 0.0,
                "lockOpticalCenter": true,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "DistortionCalibration_2": {
            "nodeType": "DistortionCalibration",
            "version": "6.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4d5d09117c5d8ada3e163c68e4096a8b509478a2",
            "inputs": {
                "input": "rel/\u00e91.json",
                "checkerboards": "",
                "undistortionModelName": "3deanamorphic4fisheye",
                "bestOnly": true,
                "handleSqueeze": false,
                "isDesqueezed": true,
                "forcedPixelAspectRatio": 0.30000000000000004,
                "lockOpticalCenter": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "DistortionCalibration_3": {
            "nodeType": "DistortionCalibration",
            "version": "6.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b91451a8d18916a3b5ded25d84add5db797fcf57",
            "inputs": {
                "input": "{DepthMapFilter_2.input}",
                "checkerboards": "{DepthMapFilter_2.depthMapsFolder}",
                "undistortionModelName": "{DepthMapFilter_2.verboseLevel}",
                "bestOnly": "{DepthMapFilter_2.computeNormalMaps}",
                "handleSqueeze": true,
                "isDesqueezed": false,
                "forcedPixelAspectRatio": "{DepthMapFilter_2.minViewAngle}",
                "lockOpticalCenter": true,
                "verboseLevel": "{DepthMapRendering_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "ExportAlembic_1": {
            "nodeType": "ExportAlembic",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "7536901a6a85a37fa3c6a0f521f5c4da68f0dd9f",
            "inputs": {
                "input": "",
                "frameRate": 24.0,
                "exportLandmarks": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/animated.abc"
            }
        },
        "ExportAlembic_2": {
            "nodeType": "ExportAlembic",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8d7492ee3eec974036da1ff13fd507d9746f10c9",
            "inputs": {
                "input": "rel/\u00e91.json",
                "frameRate": 2.5,
                "exportLandmarks": true,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/animated.abc"
            }
        },
        "ExportAlembic_3": {
            "nodeType": "ExportAlembic",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "6caaca813d964443685e4fd4ed20ec0183ed0b4d",
            "inputs": {
                "input": "{DepthMapRendering_2.input}",
                "frameRate": "{DistortionCalibration_2.forcedPixelAspectRatio}",
                "exportLandmarks": "{DistortionCalibration_2.bestOnly}",
                "verboseLevel": "{DepthMapRendering_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/animated.abc"
            }
        },
        "ExportAnimatedCamera_1": {
            "nodeType": "ExportAnimatedCamera",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3a3a68684fad8ab249fdcaba084ab97b7af649cb",
            "inputs": {
                "input": "",
                "sfmDataFilter": "",
                "viewFilter": "",
                "exportSTMaps": true,
                "exportUndistortedImages": false,
                "undistortedImageType": "exr",
                "exportFullROD": false,
                "correctPrincipalPoint": false,
                "frameRate": 24.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputCamera": "{nodeCacheFolder}/camera.abc",
                "outputUndistorted": "{nodeCacheFolder}/undistort/",
                "outputImages": "{nodeCacheFolder}/undistort/<INTRINSIC_ID>_<FILESTEM>.{undistortedImageTypeValue}"
            }
        },
        "ExportAnimatedCamera_2": {
            "nodeType": "ExportAnimatedCamera",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "6cf83b79a278a48c2056a3813526a23a1b9c3dce",
            "inputs": {
                "input": "rel/\u00e91.json",
                "sfmDataFilter": "",
                "viewFilter": "/data/x3",
                "exportSTMaps": false,
                "exportUndistortedImages": true,
                "undistortedImageType": "tif",
                "exportFullROD": true,
                "correctPrincipalPoint": true,
                "frameRate": 123456.789,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputCamera": "{nodeCacheFolder}/camera.abc",
                "outputUndistorted": "{nodeCacheFolder}/undistort/",
                "outputImages": "{nodeCacheFolder}/undistort/<INTRINSIC_ID>_<FILESTEM>.{undistortedImageTypeValue}"
            }
        },
        "ExportAnimatedCamera_3": {
            "nodeType": "ExportAnimatedCamera",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5d878d99b7a7e003ed9af4c356de7a70d001c04e",
            "inputs": {
                "input": "{DepthMapTracksInjecting_2.input}",
                "sfmDataFilter": "{DepthMapTracksInjecting_2.tracksFilename}",
                "viewFilter": "{DepthMapTracksInjecting_2.depthSource}",
                "exportSTMaps": "{DistortionCalibration_2.bestOnly}",
                "exportUndistortedImages": "{DistortionCalibration_2.handleSqueeze}",
                "undistortedImageType": "{DepthMapTracksInjecting_2.verboseLevel}",
                "exportFullROD": "{DistortionCalibration_2.isDesqueezed}",
                "correctPrincipalPoint": "{DistortionCalibration_2.lockOpticalCenter}",
                "frameRate": "{DistortionCalibration_2.forcedPixelAspectRatio}",
                "verboseLevel": "{DistortionCalibration_2.undistortionModelName}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputCamera": "{nodeCacheFolder}/camera.abc",
                "outputUndistorted": "{nodeCacheFolder}/undistort/",
                "outputImages": "{nodeCacheFolder}/undistort/<INTRINSIC_ID>_<FILESTEM>.{undistortedImageTypeValue}"
            }
        },
        "ExportColmap_1": {
            "nodeType": "ExportColmap",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "221049c710e6c76177e05c9d97582d07425fc655",
            "inputs": {
                "input": "",
                "copyImages": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ExportColmap_2": {
            "nodeType": "ExportColmap",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e50da21a532ddc8074444454b0c4f5ba908c7d99",
            "inputs": {
                "input": "rel/\u00e91.json",
                "copyImages": true,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ExportColmap_3": {
            "nodeType": "ExportColmap",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "f80629ea7432dde5f7bc3c8561c57f8a669b0fd9",
            "inputs": {
                "input": "{DistortionCalibration_2.input}",
                "copyImages": "{DistortionCalibration_2.bestOnly}",
                "verboseLevel": "{DistortionCalibration_2.undistortionModelName}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ExportColoredPointCloud_1": {
            "nodeType": "ExportColoredPointCloud",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8e3d7615e8ec03ba9d22fd798ceeea626696589a",
            "inputs": {
                "input": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/pointCloud.usda"
            }
        },
        "ExportColoredPointCloud_2": {
            "nodeType": "ExportColoredPointCloud",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4ff72134e81113cb5e398bfcee1de49d7077b9c4",
            "inputs": {
                "input": "rel/\u00e91.json",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/pointCloud.usda"
            }
        },
        "ExportColoredPointCloud_3": {
            "nodeType": "ExportColoredPointCloud",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "2966d65b1140780029dd75ab401a42307a612415",
            "inputs": {
                "input": "{ExportAlembic_2.input}",
                "verboseLevel": "{ExportAlembic_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/pointCloud.usda"
            }
        },
        "ExportDistortion_1": {
            "nodeType": "ExportDistortion",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "55c22b358a09e55fb064013d765da25285b9891e",
            "inputs": {
                "input": "",
                "exportNukeNode": true,
                "exportAnimatedNukeNode": false,
                "exportLensGridsUndistorted": true,
                "exportSTMaps": true,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "distortionNukeNode": "{nodeCacheFolder}/nukeLensDistortion_<INTRINSIC_ID>.nk",
                "lensGridsUndistorted": "{nodeCacheFolder}/lensgrid_<VIEW_ID>_undistort.exr",
                "distortionStMap": "{nodeCacheFolder}/stmap_<INTRINSIC_ID>_distort.exr",
                "undistortionStMap": "{nodeCacheFolder}/stmap_<INTRINSIC_ID>_undistort.exr"
            }
        },
        "ExportDistortion_2": {
            "nodeType": "ExportDistortion",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3ea1940ab9832523d7f117f6b8a286ada9ed86f6",
            "inputs": {
                "input": "rel/\u00e91.json",
                "exportNukeNode": false,
                "exportAnimatedNukeNode": true,
                "exportLensGridsUndistorted": false,
                "exportSTMaps": false,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "distortionNukeNode": "{nodeCacheFolder}/nukeLensDistortion_<INTRINSIC_ID>.nk",
                "lensGridsUndistorted": "{nodeCacheFolder}/lensgrid_<VIEW_ID>_undistort.exr",
                "distortionStMap": "{nodeCacheFolder}/stmap_<INTRINSIC_ID>_distort.exr",
                "undistortionStMap": "{nodeCacheFolder}/stmap_<INTRINSIC_ID>_undistort.exr"
            }
        },
        "ExportDistortion_3": {
            "nodeType": "ExportDistortion",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3c23212d445cb62496ba3613d423fe415fd6ad01",
            "inputs": {
                "input": "{ExportAnimatedCamera_2.input}",
                "exportNukeNode": "{ExportAnimatedCamera_2.exportSTMaps}",
                "exportAnimatedNukeNode": "{ExportAnimatedCamera_2.exportUndistortedImages}",
                "exportLensGridsUndistorted": "{ExportAnimatedCamera_2.correctPrincipalPoint}",
                "exportSTMaps": "{ExportColmap_2.copyImages}",
                "verboseLevel": "{ExportAnimatedCamera_2.undistortedImageType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "distortionNukeNode": "{nodeCacheFolder}/nukeLensDistortion_<INTRINSIC_ID>.nk",
                "lensGridsUndistorted": "{nodeCacheFolder}/lensgrid_<VIEW_ID>_undistort.exr",
                "distortionStMap": "{nodeCacheFolder}/stmap_<INTRINSIC_ID>_distort.exr",
                "undistortionStMap": "{nodeCacheFolder}/stmap_<INTRINSIC_ID>_undistort.exr"
            }
        },
        "ExportImages_1": {
            "nodeType": "ExportImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "7ef0cc3d96cc2f8dbcd9096d3d9e51eed509e9f9",
            "inputs": {
                "input": "",
                "target": "",
                "masksFolders": [],
                "outputFileType": "exr",
                "evCorrection": false,
                "exportFullROD": false,
                "namingMode": "viewid",
                "maskExtension": "png",
                "storageDataType": "halfFinite",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "undistorted": "{nodeCacheFolder}/<VIEW_ID>.{outputFileTypeValue}",
                "outputSfMData": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "ExportImages_2": {
            "nodeType": "ExportImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "be26d78e1f762478765663c77bcb64b7f9ca93a4",
            "inputs": {
                "input": "rel/\u00e91.json",
                "target": "",
                "masksFolders": [
                    "/data/x3",
                    "/data/a b/d4.sfm"
                ],
                "outputFileType": "png",
                "evCorrection": true,
                "exportFullROD": true,
                "namingMode": "keep",
                "maskExtension": "exr",
                "storageDataType": "halfFinite",
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "undistorted": "{nodeCacheFolder}/<FILESTEM>.{outputFileTypeValue}",
                "outputSfMData": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "ExportImages_3": {
            "nodeType": "ExportImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "4963818d6e5982ec9fa3b6152b8cb611e11b9927",
            "inputs": {
                "input": "{ExportColmap_2.input}",
                "target": "{ExportColmap_2.output}",
                "masksFolders": [
                    "{ExportDistortion_2.output}"
                ],
                "outputFileType": "{ExportColmap_2.verboseLevel}",
                "evCorrection": "{ExportColmap_2.copyImages}",
                "exportFullROD": "{ExportDistortion_2.exportNukeNode}",
                "namingMode": "{ExportColoredPointCloud_2.verboseLevel}",
                "maskExtension": "{ExportDistortion_2.verboseLevel}",
                "storageDataType": "halfFinite",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "undistorted": "{nodeCacheFolder}/<FILESTEM>.{outputFileTypeValue}",
                "outputSfMData": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "ExportMatches_1": {
            "nodeType": "ExportMatches",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "6e27ebe69fad25d1996c983bea5dcad459c4557b",
            "inputs": {
                "input": "",
                "describerTypes": [
                    "dspsift"
                ],
                "featuresFolders": [],
                "matchesFolders": [],
                "filterA": "",
                "filterB": "",
                "randomSeed": 1,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ExportMatches_2": {
            "nodeType": "ExportMatches",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5e154643516f56f03c266d39579879fd6133fe7c",
            "inputs": {
                "input": "rel/\u00e91.json",
                "describerTypes": [
                    "sift_upright",
                    "dspsift"
                ],
                "featuresFolders": [
                    "/data/x3",
                    "/data/a b/d4.sfm"
                ],
                "matchesFolders": [
                    "rel/\u00e95.json",
                    ""
                ],
                "filterA": "/data/x7",
                "filterB": "/data/a b/d8.sfm",
                "randomSeed": 43,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ExportMatches_3": {
            "nodeType": "ExportMatches",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ee40c30b7393b291f62b1726cbd040fab8c65f2d",
            "inputs": {
                "input": "{ExportColoredPointCloud_2.input}",
                "describerTypes": [
                    "dspsift"
                ],
                "featuresFolders": "{ExportImages_2.masksFolders}",
                "matchesFolders": [
                    "{ExportImages_2.outputSfMData}"
                ],
                "filterA": "{ExportColoredPointCloud_2.output}",
                "filterB": "{ExportDistortion_2.input}",
                "randomSeed": 1,
                "verboseLevel": "{ExportColoredPointCloud_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ExportMeshUSD_1": {
            "nodeType": "ExportMeshUSD",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "02094cb411b113567bcafd51f9413357c280b50c",
            "inputs": {
                "input": "",
                "fileType": "usda",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/output.{fileTypeValue}"
            }
        },
        "ExportMeshUSD_2": {
            "nodeType": "ExportMeshUSD",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "23362c029afedf8733d4a972f3f79c896567b3c0",
            "inputs": {
                "input": "rel/\u00e91.json",
                "fileType": "usdz",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/output.{fileTypeValue}"
            }
        },
        "ExportMeshUSD_3": {
            "nodeType": "ExportMeshUSD",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5218397a96efd05b1e9aad504c74d73e7f9a1120",
            "inputs": {
                "input": "{ExportDistortion_2.input}",
                "fileType": "{ExportDistortion_2.verboseLevel}",
                "verboseLevel": "{ExportImages_2.outputFileType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/output.{fileTypeValue}"
            }
        },
        "ExportUSD_1": {
            "nodeType": "ExportUSD",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9151d61ac603b0ae1b62d070925e3755337ef5a3",
            "inputs": {
                "input": "",
                "frameRate": 24.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/animated.usda"
            }
        },
        "ExportUSD_2": {
            "nodeType": "ExportUSD",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "61cad6c048c2b17b20c46641aaae40ebd1e483d2",
            "inputs": {
                "input": "rel/\u00e91.json",
                "frameRate": 2.5,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/animated.usda"
            }
        },
        "ExportUSD_3": {
            "nodeType": "ExportUSD",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9444c07ebbc033b4259e0867322c30cee9c9c635",
            "inputs": {
                "input": "{ExportImages_2.input}",
                "frameRate": 24.0,
                "verboseLevel": "{ExportImages_2.outputFileType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/animated.usda"
            }
        },
        "ExtractMetadata_1": {
            "nodeType": "ExtractMetadata",
            "version": "0.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "589cd9223e8adc022d77002cdfd6a88287cfe115",
            "inputs": {
                "input": "",
                "keepFilename": false,
                "extension": "txt",
                "arguments": "",
                "insertInSfm": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ExtractMetadata_2": {
            "nodeType": "ExtractMetadata",
            "version": "0.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1ba1df38b7ab02f4ea79fc54696368b6e74ae23d",
            "inputs": {
                "input": "rel/\u00e91.json",
                "keepFilename": true,
                "extension": "txt",
                "arguments": "x y 4",
                "insertInSfm": true,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ExtractMetadata_3": {
            "nodeType": "ExtractMetadata",
            "version": "0.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b2d6ba28f13039debc12c52c211c57b171483ee9",
            "inputs": {
                "input": "{ExportMatches_2.input}",
                "keepFilename": false,
                "extension": "{ExportMatches_2.verboseLevel}",
                "arguments": "",
                "insertInSfm": false,
                "verboseLevel": "{ExportMeshUSD_2.fileType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureExtraction_1": {
            "nodeType": "FeatureExtraction",
            "version": "1.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "bf0776bb9f8cd80064bcac5b133606aeba8f9ce9",
            "inputs": {
                "input": "",
                "masksFolder": "",
                "maskExtension": "png",
                "maskInvert": false,
                "describerTypes": [
                    "dspsift"
                ],
                "describerPreset": "normal",
                "maxNbFeatures": 0,
                "describerQuality": "normal",
                "contrastFiltering": "GridSort",
                "relativePeakThreshold": 0.01,
                "gridFiltering": true,
                "workingColorSpace": "sRGB",
                "forceCpuExtraction": true,
                "maxThreads": 0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureExtraction_2": {
            "nodeType": "FeatureExtraction",
            "version": "1.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "8d4743ba53324de2f39d5e30babb777912f93000",
            "inputs": {
                "input": "rel/\u00e91.json",
                "masksFolder": "",
                "maskExtension": "png",
                "maskInvert": true,
                "describerTypes": [
                    "akaze_liop",
                    "akaze_mldb"
                ],
                "describerPreset": "low",
                "maxNbFeatures": 29,
                "describerQuality": "high",
                "contrastFiltering": "AdaptiveToMedianVariance",
                "relativePeakThreshold": 10.5,
                "gridFiltering": false,
                "workingColorSpace": "CanonLog2 CinemaGamut D55",
                "forceCpuExtraction": false,
                "maxThreads": 78,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureExtraction_3": {
            "nodeType": "FeatureExtraction",
            "version": "1.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "626401e49217e2cd91e702292d1905c15a240458",
            "inputs": {
                "input": "{ExportMeshUSD_2.input}",
                "masksFolder": "{ExportMeshUSD_2.output}",
                "maskExtension": "{ExportMeshUSD_2.fileType}",
                "maskInvert": "{ExtractMetadata_2.keepFilename}",
                "describerTypes": [
                    "dspsift"
                ],
                "describerPreset": "{ExportMeshUSD_2.verboseLevel}",
                "maxNbFeatures": 0,
                "describerQuality": "{ExportUSD_2.verboseLevel}",
                "contrastFiltering": "{ExtractMetadata_2.extension}",
                "relativePeakThreshold": "{ExportUSD_2.frameRate}",
                "gridFiltering": "{ExtractMetadata_2.insertInSfm}",
                "workingColorSpace": "{ExtractMetadata_2.verboseLevel}",
                "forceCpuExtraction": true,
                "maxThreads": 0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureMatching_1": {
            "nodeType": "FeatureMatching",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "ff1ac55e53f7866dca059c6ca67cc464b0cd9652",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "imagePairsList": "",
                "describerTypes": [
                    "dspsift"
                ],
                "photometricMatchingMethod": "ANN_L2",
                "geometricEstimator": "acransac",
                "geometricFilterType": "fundamental_matrix",
                "distanceRatio": 0.8,
                "maxIteration": 50000,
                "geometricError": 0.0,
                "knownPosesGeometricErrorMax": 5.0,
                "minRequired2DMotion": -1.0,
                "maxMatches": 0,
                "savePutativeMatches": false,
                "crossMatching": false,
                "guidedMatching": false,
                "matchFromKnownCameraPoses": false,
                "exportDebugFiles": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureMatching_2": {
            "nodeType": "FeatureMatching",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "46cbc127437e4fa436dbb781ced32a0212b2a01e",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "imagePairsList": "/data/a b/d4.sfm",
                "describerTypes": [
                    "akaze_liop",
                    "akaze_mldb"
                ],
                "photometricMatchingMethod": "ANN_L2",
                "geometricEstimator": "loransac",
                "geometricFilterType": "essential_matrix",
                "distanceRatio": 123456.789,
                "maxIteration": 50,
                "geometricError": 2.5e-07,
                "knownPosesGeometricErrorMax": 12.5,
                "minRequired2DMotion": 1e-05,
                "maxMatches": 78,
                "savePutativeMatches": true,
                "crossMatching": true,
                "guidedMatching": true,
                "matchFromKnownCameraPoses": true,
                "exportDebugFiles": true,
                "randomSeed": 120,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureMatching_3": {
            "nodeType": "FeatureMatching",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "f726b8fc9fdf0f0b9e1541ec5af5370791537c0b",
            "inputs": {
                "input": "{ExportUSD_2.input}",
                "featuresFolders": [
                    "{FeatureExtraction_2.output}"
                ],
                "imagePairsList": "{ExportUSD_2.output}",
                "describerTypes": "{FeatureExtraction_2.describerTypes}",
                "photometricMatchingMethod": "{ExportUSD_2.verboseLevel}",
                "geometricEstimator": "{ExtractMetadata_2.extension}",
                "geometricFilterType": "{ExtractMetadata_2.verboseLevel}",
                "distanceRatio": "{ExportUSD_2.frameRate}",
                "maxIteration": "{FeatureExtraction_2.maxThreads}",
                "geometricError": "{FeatureExtraction_2.relativePeakThreshold}",
                "knownPosesGeometricErrorMax": 5.0,
                "minRequired2DMotion": -1.0,
                "maxMatches": 0,
                "savePutativeMatches": "{ExtractMetadata_2.keepFilename}",
                "crossMatching": "{ExtractMetadata_2.insertInSfm}",
                "guidedMatching": "{FeatureExtraction_2.maskInvert}",
                "matchFromKnownCameraPoses": "{FeatureExtraction_2.gridFiltering}",
                "exportDebugFiles": "{FeatureExtraction_2.forceCpuExtraction}",
                "randomSeed": 5489,
                "verboseLevel": "{FeatureExtraction_2.maskExtension}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureRepeatability_1": {
            "nodeType": "FeatureRepeatability",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "355357e82f71d58077c8af79c7dfc4d18aa6331c",
            "inputs": {
                "input": "",
                "describerTypes": [
                    "sift"
                ],
                "describerPreset": "normal",
                "describerQuality": "normal",
                "contrastFiltering": "Static",
                "relativePeakThreshold": 0.01,
                "gridFiltering": true,
                "forceCpuExtraction": true,
                "invalidate": 0,
                "comments": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureRepeatability_2": {
            "nodeType": "FeatureRepeatability",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "6582cf109ea60f0c5e52dcbee22df96572f36d27",
            "inputs": {
                "input": "rel/\u00e91.json",
                "describerTypes": [
                    "sift_upright",
                    "dspsift"
                ],
                "describerPreset": "high",
                "describerQuality": "ultra",
                "contrastFiltering": "GridSortScaleSteps",
                "relativePeakThreshold": 6.5,
                "gridFiltering": false,
                "forceCpuExtraction": false,
                "invalidate": 43,
                "comments": "\u00e9\n10",
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureRepeatability_3": {
            "nodeType": "FeatureRepeatability",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3f5383fcdfd8e446b9093cd1de0f9996b3e11891",
            "inputs": {
                "input": "{ExtractMetadata_2.input}",
                "describerTypes": "{FeatureExtraction_2.describerTypes}",
                "describerPreset": "{ExtractMetadata_2.extension}",
                "describerQuality": "{ExtractMetadata_2.verboseLevel}",
                "contrastFiltering": "{FeatureExtraction_2.maskExtension}",
                "relativePeakThreshold": "{FeatureExtraction_2.relativePeakThreshold}",
                "gridFiltering": "{ExtractMetadata_2.keepFilename}",
                "forceCpuExtraction": "{ExtractMetadata_2.insertInSfm}",
                "invalidate": "{FeatureExtraction_2.maxThreads}",
                "comments": "{ExtractMetadata_2.arguments}",
                "verboseLevel": "{FeatureExtraction_2.describerPreset}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterApplying_1": {
            "nodeType": "GeometricFilterApplying",
            "version": "1.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "21567b94fe6f5b7f3a201df242ba26409ec040e6",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "matchesFolders": [],
                "filters": "",
                "describerTypes": [
                    "dspsift"
                ],
                "maxMatches": 0,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterApplying_2": {
            "nodeType": "GeometricFilterApplying",
            "version": "1.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "b73c13acc3c707efd86e6aacd65f8de6fdef0f73",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "matchesFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "filters": "",
                "describerTypes": [
                    "cctag3"
                ],
                "maxMatches": 36,
                "randomSeed": 43,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterApplying_3": {
            "nodeType": "GeometricFilterApplying",
            "version": "1.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "a5f6e9f06f99ca6dadc46a3eb98ad63c898d64e7",
            "inputs": {
                "input": "{FeatureExtraction_2.input}",
                "featuresFolders": "{FeatureMatching_2.featuresFolders}",
                "matchesFolders": [
                    "{FeatureRepeatability_2.output}"
                ],
                "filters": "{FeatureExtraction_2.masksFolder}",
                "describerTypes": "{FeatureExtraction_2.describerTypes}",
                "maxMatches": "{FeatureExtraction_2.maxThreads}",
                "randomSeed": "{FeatureMatching_2.maxIteration}",
                "verboseLevel": "{FeatureExtraction_2.maskExtension}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterEstimating_1": {
            "nodeType": "GeometricFilterEstimating",
            "version": "1.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "e09f269aff474fa58e42d1e5d91add2c580ee397",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "matchesFolders": [],
                "describerTypes": [
                    "dspsift"
                ],
                "maxIteration": 50000,
                "geometricError": 0.0,
                "minMatches": 0,
                "maxMatches": 0,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterEstimating_2": {
            "nodeType": "GeometricFilterEstimating",
            "version": "1.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "7a24e12fd6b4cf3c433c2b7d81ecd91d2d2afb57",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "matchesFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "describerTypes": [],
                "maxIteration": 29,
                "geometricError": 8.5,
                "minMatches": 43,
                "maxMatches": 50,
                "randomSeed": 57,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterEstimating_3": {
            "nodeType": "GeometricFilterEstimating",
            "version": "1.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "aa27ef0dd625a55e0c76b50db9089f8f8a2b7334",
            "inputs": {
                "input": "{FeatureMatching_2.input}",
                "featuresFolders": "{FeatureMatching_2.featuresFolders}",
                "matchesFolders": "{GeometricFilterApplying_2.featuresFolders}",
                "describerTypes": "{FeatureMatching_2.describerTypes}",
                "maxIteration": "{FeatureMatching_2.maxIteration}",
                "geometricError": "{FeatureMatching_2.distanceRatio}",
                "minMatches": "{FeatureMatching_2.maxMatches}",
                "maxMatches": "{FeatureMatching_2.randomSeed}",
                "randomSeed": "{FeatureRepeatability_2.invalidate}",
                "verboseLevel": "{FeatureMatching_2.photometricMatchingMethod}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterFromPoses_1": {
            "nodeType": "GeometricFilterFromPoses",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b4df8902fb3a8dcb06668f1ebd9116fb580b7fce",
            "inputs": {
                "input": "",
                "threshold": 4.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterFromPoses_2": {
            "nodeType": "GeometricFilterFromPoses",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c8ff0910d863ee960ccf8a5620c46b673b8325bc",
            "inputs": {
                "input": "rel/\u00e91.json",
                "threshold": 2.5,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GeometricFilterFromPoses_3": {
            "nodeType": "GeometricFilterFromPoses",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "fd9608bca4a03ab75de1d0032662988e360b6402",
            "inputs": {
                "input": "{FeatureRepeatability_2.input}",
                "threshold": "{GeometricFilterEstimating_2.geometricError}",
                "verboseLevel": "{FeatureRepeatability_2.describerPreset}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "GlobalPositionEstimating_1": {
            "nodeType": "GlobalPositionEstimating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "77bda368a9c0f78cadc6588bb86863baba34c867",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "GlobalPositionEstimating_2": {
            "nodeType": "GlobalPositionEstimating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "2c9fe59bba7fd58b0cb8a46c661112964ce56c14",
            "inputs": {
                "input": "rel/\u00e91.json",
                "tracksFilename": "",
                "randomSeed": 1,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "GlobalPositionEstimating_3": {
            "nodeType": "GlobalPositionEstimating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c9bb24a3274cac1ea2390be3c74356a23ea75bc5",
            "inputs": {
                "input": "{GeometricFilterApplying_2.input}",
                "tracksFilename": "{GeometricFilterApplying_2.filters}",
                "randomSeed": "{GeometricFilterApplying_2.maxMatches}",
                "verboseLevel": "{GeometricFilterApplying_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "GlobalRotationEstimating_1": {
            "nodeType": "GlobalRotationEstimating",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "2292a933fa4eeb7429141d07a0f765b0f6a52644",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "pairs": "",
                "rotationAveragingMethod": "L2_minimization",
                "angularTolerance": 5.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "GlobalRotationEstimating_2": {
            "nodeType": "GlobalRotationEstimating",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "de92d3e47ff74d0b2cab6f4f6545d998f684cfff",
            "inputs": {
                "input": "rel/\u00e91.json",
                "tracksFilename": "",
                "pairs": "/data/x3",
                "rotationAveragingMethod": "L1_minimization",
                "angularTolerance": -1.5,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "GlobalRotationEstimating_3": {
            "nodeType": "GlobalRotationEstimating",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "74c6f9f73823d22443de91bc6e70154bbfd86f1e",
            "inputs": {
                "input": "{GeometricFilterEstimating_2.input}",
                "tracksFilename": "{GeometricFilterEstimating_2.output}",
                "pairs": "{GeometricFilterFromPoses_2.input}",
                "rotationAveragingMethod": "{GeometricFilterEstimating_2.verboseLevel}",
                "angularTolerance": "{GeometricFilterEstimating_2.geometricError}",
                "verboseLevel": "{GeometricFilterFromPoses_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "GlobalSfM_1": {
            "nodeType": "GlobalSfM",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3f17519e8e33e868732ac31f326f5fb651b945b4",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "matchesFolders": [],
                "describerTypes": [
                    "dspsift"
                ],
                "rotationAveraging": "L2_minimization",
                "translationAveraging": "L1_soft_minimization",
                "lockAllIntrinsics": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "GlobalSfM_2": {
            "nodeType": "GlobalSfM",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5178db02b3d8ea26bcdfd0dd686537fdef138015",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "matchesFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "describerTypes": [],
                "rotationAveraging": "L2_minimization",
                "translationAveraging": "L1_soft_minimization",
                "lockAllIntrinsics": true,
                "randomSeed": 50,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "GlobalSfM_3": {
            "nodeType": "GlobalSfM",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e434e1ace821319d3442623ef7e1030cb808f5f1",
            "inputs": {
                "input": "{GeometricFilterFromPoses_2.input}",
                "featuresFolders": [
                    "{GlobalRotationEstimating_2.output}"
                ],
                "matchesFolders": [
                    "{GlobalRotationEstimating_2.output}"
                ],
                "describerTypes": [
                    "dspsift"
                ],
                "rotationAveraging": "{GeometricFilterFromPoses_2.verboseLevel}",
                "translationAveraging": "{GlobalPositionEstimating_2.verboseLevel}",
                "lockAllIntrinsics": false,
                "randomSeed": "{GlobalPositionEstimating_2.randomSeed}",
                "verboseLevel": "{GlobalRotationEstimating_2.rotationAveragingMethod}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "ImageMasking_1": {
            "nodeType": "ImageMasking",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "b000a82dc7170a00c1ad6c733fb1963a27e93325",
            "inputs": {
                "input": "",
                "algorithm": "HSV",
                "hsv": {
                    "hsvHue": 0.33,
                    "hsvHueRange": 0.1,
                    "hsvMinSaturation": 0.3,
                    "hsvMaxSaturation": 1.0,
                    "hsvMinValue": 0.3,
                    "hsvMaxValue": 1.0
                },
                "invert": true,
                "growRadius": 0,
                "shrinkRadius": 0,
                "depthMapFolder": "",
                "depthMapExp": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ImageMasking_2": {
            "nodeType": "ImageMasking",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "d8ded3377b6264f425242775e672c42fea4c07b1",
            "inputs": {
                "input": "rel/\u00e91.json",
                "algorithm": "HSV",
                "hsv": {
                    "hsvHue": 1e+16,
                    "hsvHueRange": 4.5,
                    "hsvMinSaturation": -1.5,
                    "hsvMaxSaturation": 6.5,
                    "hsvMinValue": 0.30000000000000004,
                    "hsvMaxValue": 8.5
                },
                "invert": false,
                "growRadius": 50,
                "shrinkRadius": 57,
                "depthMapFolder": "/data/a b/d12.sfm",
                "depthMapExp": "it's \"13\"",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ImageMasking_3": {
            "nodeType": "ImageMasking",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "2f9dbfc5f6d76ebe2f2fe83f8660d830818ba123",
            "inputs": {
                "input": "{GlobalPositionEstimating_2.input}",
                "algorithm": "{GlobalPositionEstimating_2.verboseLevel}",
                "hsv": {
                    "hsvHue": 0.33,
                    "hsvHueRange": 0.1,
                    "hsvMinSaturation": 0.3,
                    "hsvMaxSaturation": 1.0,
                    "hsvMinValue": 0.3,
                    "hsvMaxValue": 1.0
                },
                "invert": "{GlobalSfM_2.lockAllIntrinsics}",
                "growRadius": "{GlobalPositionEstimating_2.randomSeed}",
                "shrinkRadius": "{GlobalSfM_2.randomSeed}",
                "depthMapFolder": "{GlobalPositionEstimating_2.tracksFilename}",
                "depthMapExp": "",
                "verboseLevel": "{GlobalRotationEstimating_2.rotationAveragingMethod}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ImageMatchingMultiSfM_1": {
            "nodeType": "ImageMatchingMultiSfM",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "18c9ab5def2cc17b1697a1bc7fa238a82d04c289",
            "inputs": {
                "input": "",
                "inputB": "",
                "featuresFolders": [],
                "method": "SequentialAndVocabularyTree",
                "tree": "${ALICEVISION_VOCTREE}",
                "weights": "",
                "matchingMode": "a/a+a/b",
                "removeDuplicates": true,
                "minNbImages": 200,
                "maxDescriptors": 500,
                "nbMatches": 40,
                "nbNeighbors": 5,
                "nbKeyframes": 1,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/imageMatches.txt",
                "outputCombinedSfM": "{nodeCacheFolder}/combineSfM.sfm"
            }
        },
        "ImageMatchingMultiSfM_2": {
            "nodeType": "ImageMatchingMultiSfM",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4e393ffd88aa28c5326221ae9cfb8e11c7b82f0b",
            "inputs": {
                "input": "rel/\u00e91.json",
                "inputB": "",
                "featuresFolders": [
                    "/data/x3",
                    "/data/a b/d4.sfm"
                ],
                "method": "VocabularyTree",
                "tree": "",
                "weights": "/data/x7",
                "matchingMode": "a/b",
                "removeDuplicates": false,
                "minNbImages": 50,
                "maxDescriptors": 57,
                "nbMatches": 64,
                "nbNeighbors": 71,
                "nbKeyframes": 78,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/imageMatches.txt",
                "outputCombinedSfM": "{nodeCacheFolder}/combineSfM.sfm"
            }
        },
        "ImageMatchingMultiSfM_3": {
            "nodeType": "ImageMatchingMultiSfM",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "2b7e2e438e927fb9ce2d10b08d8ba6cc994a40cc",
            "inputs": {
                "input": "{GlobalSfM_2.input}",
                "inputB": "{GlobalSfM_2.output}",
                "featuresFolders": "{GlobalSfM_2.featuresFolders}",
                "method": "{GlobalSfM_2.rotationAveraging}",
                "tree": "{GlobalSfM_2.outputViewsAndPoses}",
                "weights": "{GlobalSfM_2.extraInfoFolder}",
                "matchingMode": "{GlobalSfM_2.translationAveraging}",
                "removeDuplicates": "{GlobalSfM_2.lockAllIntrinsics}",
                "minNbImages": "{GlobalSfM_2.randomSeed}",
                "maxDescriptors": "{ImageMasking_2.growRadius}",
                "nbMatches": "{ImageMasking_2.shrinkRadius}",
                "nbNeighbors": 5,
                "nbKeyframes": 1,
                "verboseLevel": "{GlobalSfM_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/imageMatches.txt",
                "outputCombinedSfM": "{nodeCacheFolder}/combineSfM.sfm"
            }
        },
        "ImageMatching_1": {
            "nodeType": "ImageMatching",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "14331d52aadceaad454ecb678c3d5a915fe16c4d",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "method": "SequentialAndVocabularyTree",
                "tree": "${ALICEVISION_VOCTREE}",
                "weights": "",
                "minNbImages": 200,
                "maxDescriptors": 500,
                "nbMatches": 40,
                "nbNeighbors": 5,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/imageMatches.txt"
            }
        },
        "ImageMatching_2": {
            "nodeType": "ImageMatching",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4d8d2cb7ef8b53d7c7529cf70e13c07f94b23cf2",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "method": "Frustum",
                "tree": "rel/\u00e95.json",
                "weights": "",
                "minNbImages": 29,
                "maxDescriptors": 36,
                "nbMatches": 43,
                "nbNeighbors": 50,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/imageMatches.txt"
            }
        },
        "ImageMatching_3": {
            "nodeType": "ImageMatching",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ba5c197f28d08018e338fe36c76f6c78a7e29c4d",
            "inputs": {
                "input": "{GlobalRotationEstimating_2.input}",
                "featuresFolders": "{GlobalSfM_2.featuresFolders}",
                "method": "{GlobalRotationEstimating_2.rotationAveragingMethod}",
                "tree": "{GlobalRotationEstimating_2.tracksFilename}",
                "weights": "{GlobalRotationEstimating_2.pairs}",
                "minNbImages": "{GlobalSfM_2.randomSeed}",
                "maxDescriptors": "{ImageMasking_2.growRadius}",
                "nbMatches": "{ImageMasking_2.shrinkRadius}",
                "nbNeighbors": 5,
                "verboseLevel": "{GlobalRotationEstimating_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/imageMatches.txt"
            }
        },
        "ImageProcessing_1": {
            "nodeType": "ImageProcessing",
            "version": "4.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 30,
                "size": 0,
                "split": 0
            },
            "uid": "35a477d8012bd6072dd5d06ffaf1edacd52bfac8",
            "inputs": {
                "input": "",
                "metadataFolders": [],
                "extension": "",
                "customOutputFolder": "",
                "reconstructedViewsOnly": false,
                "keepImageFilename": false,
                "channelSelection": "all",
                "forcedPixelAspectRatio": 0.0,
                "reorient": false,
                "fixNonFinite": false,
                "exposureCompensation": false,
                "rawAutoBright": false,
                "rawExposureAdjust": 0.0,
                "lensCorrection": {
                    "lensCorrectionEnabled": false,
                    "geometry": false,
                    "vignetting": false,
                    "chromaticAberration": false
                },
                "scaleFactor": 1.0,
                "maxWidth": 0,
                "maxHeight": 0,
                "contrast": 1.0,
                "medianFilter": 0,
                "fillHoles": false,
                "sharpenFilter": {
                    "sharpenFilterEnabled": false,
                    "width": 3,
                    "contrast": 1.0,
                    "threshold": 0.0
                },
                "bilateralFilter": {
                    "bilateralFilterEnabled": false,
                    "bilateralFilterDistance": 0,
                    "bilateralFilterSigmaSpace": 0.0,
                    "bilateralFilterSigmaColor": 0.0
                },
                "claheFilter": {
                    "claheEnabled": false,
                    "claheClipLimit": 4.0,
                    "claheTileGridSize": 8
                },
                "noiseFilter": {
                    "noiseEnabled": false,
                    "noiseMethod": "uniform",
                    "noiseA": 0.0,
                    "noiseB": 1.0,
                    "noiseMono": true
                },
                "nlmFilter": {
                    "nlmFilterEnabled": false,
                    "nlmFilterH": 5.0,
                    "nlmFilterHColor": 10.0,
                    "nlmFilterTemplateWindowSize": 7,
                    "nlmFilterSearchWindowSize": 21
                },
                "parFilter": {
                    "parEnabled": false,
                    "parRowDecimation": false
                },
                "outputFormat": "rgba",
                "inputColorSpace": "AUTO",
                "outputColorSpace": "AUTO",
                "workingColorSpace": "Linear",
                "rawColorInterpretation": "DCPLinearProcessing",
                "applyDcpMetadata": false,
                "colorProfileDatabase": "${ALICEVISION_COLOR_PROFILE_DB}",
                "errorOnMissingColorProfile": true,
                "useDCPColorMatrixOnly": true,
                "doWBAfterDemosaicing": false,
                "demosaicingAlgo": "AHD",
                "highlightMode": 0,
                "correlatedColorTemperature": -1.0,
                "lensCorrectionProfileInfo": "${ALICEVISION_LENS_PROFILE_INFO}",
                "lensCorrectionProfileSearchIgnoreCameraModel": true,
                "storageDataType": "float",
                "exrCompressionMethod": "auto",
                "exrCompressionLevel": 0,
                "jpegCompress": true,
                "jpegQuality": 90,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outSfMData": "",
                "output": "{nodeCacheFolder}",
                "outputImages": "/ImageProcessing/35a477d8012bd6072dd5d06ffaf1edacd52bfac8/<VIEW_ID>.*"
            }
        },
        "ImageProcessing_2": {
            "nodeType": "ImageProcessing",
            "version": "4.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 30,
                "size": 0,
                "split": 0
            },
            "uid": "a075851b946c6bd1a4b004f64d48b475ef69ab5e",
            "inputs": {
                "input": "rel/\u00e91.json",
                "metadataFolders": [
                    "",
                    "/data/x3"
                ],
                "extension": "png",
                "customOutputFolder": "rel/\u00e95.json",
                "reconstructedViewsOnly": true,
                "keepImageFilename": true,
                "channelSelection": "all",
                "forcedPixelAspectRatio": 123456.789,
                "reorient": true,
                "fixNonFinite": true,
                "exposureCompensation": true,
                "rawAutoBright": true,
                "rawExposureAdjust": 14.5,
                "lensCorrection": {
                    "lensCorrectionEnabled": true,
                    "geometry": true,
                    "vignetting": true,
                    "chromaticAberration": true
                },
                "scaleFactor": 0.30000000000000004,
                "maxWidth": 120,
                "maxHeight": 127,
                "contrast": 22.5,
                "medianFilter": 141,
                "fillHoles": true,
                "sharpenFilter": {
                    "sharpenFilterEnabled": true,
                    "width": 162,
                    "contrast": 1e+16,
                    "threshold": 28.5
                },
                "bilateralFilter": {
                    "bilateralFilterEnabled": true,
                    "bilateralFilterDistance": 190,
                    "bilateralFilterSigmaSpace": 0.30000000000000004,
                    "bilateralFilterSigmaColor": 32.5
                },
                "claheFilter": {
                    "claheEnabled": true,
                    "claheClipLimit": 34.5,
                    "claheTileGridSize": 225
                },
                "noiseFilter": {
                    "noiseEnabled": true,
                    "noiseMethod": "gaussian",
                    "noiseA": 38.5,
                    "noiseB": 1e+16,
                    "noiseMono": false
                },
                "nlmFilter": {
                    "nlmFilterEnabled": true,
                    "nlmFilterH": 42.5,
                    "nlmFilterHColor": 0.30000000000000004,
                    "nlmFilterTemplateWindowSize": 288,
                    "nlmFilterSearchWindowSize": 295
                },
                "parFilter": {
                    "parEnabled": true,
                    "parRowDecimation": true
                },
                "outputFormat": "rgba",
                "inputColorSpace": "ACEScg",
                "outputColorSpace": "Linear ARRI Wide Gamut 3",
                "workingColorSpace": "ARRI LogC3 (EI800)",
                "rawColorInterpretation": "DCPMetadata",
                "applyDcpMetadata": true,
                "colorProfileDatabase": "",
                "errorOnMissingColorProfile": false,
                "useDCPColorMatrixOnly": false,
                "doWBAfterDemosaicing": true,
                "demosaicingAlgo": "PPG",
                "highlightMode": 9,
                "correlatedColorTemperature": 60.5,
                "lensCorrectionProfileInfo": "rel/\u00e961.json",
                "lensCorrectionProfileSearchIgnoreCameraModel": false,
                "storageDataType": "auto",
                "exrCompressionMethod": "dwaa",
                "exrCompressionLevel": 435,
                "jpegCompress": false,
                "jpegQuality": 449,
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outSfMData": "",
                "output": "rel/\u00e95.json",
                "outputImages": "rel/\u00e95.json/<FILESTEM>.png"
            }
        },
        "ImageProcessing_3": {
            "nodeType": "ImageProcessing",
            "version": "4.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 30,
                "size": 0,
                "split": 0
            },
            "uid": "646aec5b4dff37b9559da9d2fcc70287162cf65e",
            "inputs": {
                "input": "{ImageMasking_2.input}",
                "metadataFolders": "{ImageMatching_2.featuresFolders}",
                "extension": "{ImageMasking_2.algorithm}",
                "customOutputFolder": "{ImageMasking_2.depthMapFolder}",
                "reconstructedViewsOnly": "{ImageMasking_2.invert}",
                "keepImageFilename": "{ImageMatchingMultiSfM_2.removeDuplicates}",
                "channelSelection": "{ImageMasking_2.verboseLevel}",
                "forcedPixelAspectRatio": 0.0,
                "reorient": false,
                "fixNonFinite": false,
                "exposureCompensation": false,
                "rawAutoBright": false,
                "rawExposureAdjust": 0.0,
                "lensCorrection": {
                    "lensCorrectionEnabled": false,
                    "geometry": false,
                    "vignetting": false,
                    "chromaticAberration": false
                },
                "scaleFactor": 1.0,
                "maxWidth": "{ImageMasking_2.growRadius}",
                "maxHeight": "{ImageMasking_2.shrinkRadius}",
                "contrast": 1.0,
                "medianFilter": "{ImageMatchingMultiSfM_2.minNbImages}",
                "fillHoles": false,
                "sharpenFilter": {
                    "sharpenFilterEnabled": false,
                    "width": 3,
                    "contrast": 1.0,
                    "threshold": 0.0
                },
                "bilateralFilter": {
                    "bilateralFilterEnabled": false,
                    "bilateralFilterDistance": 0,
                    "bilateralFilterSigmaSpace": 0.0,
                    "bilateralFilterSigmaColor": 0.0
                },
                "claheFilter": {
                    "claheEnabled": false,
                    "claheClipLimit": 4.0,
                    "claheTileGridSize": 8
                },
                "noiseFilter": {
                    "noiseEnabled": false,
                    "noiseMethod": "uniform",
                    "noiseA": 0.0,
                    "noiseB": 1.0,
                    "noiseMono": true
                },
                "nlmFilter": {
                    "nlmFilterEnabled": false,
                    "nlmFilterH": 5.0,
                    "nlmFilterHColor": 10.0,
                    "nlmFilterTemplateWindowSize": 7,
                    "nlmFilterSearchWindowSize": 21
                },
                "parFilter": {
                    "parEnabled": false,
                    "parRowDecimation": false
                },
                "outputFormat": "{ImageMatching_2.method}",
                "inputColorSpace": "{ImageMatching_2.verboseLevel}",
                "outputColorSpace": "{ImageMatchingMultiSfM_2.method}",
                "workingColorSpace": "{ImageMatchingMultiSfM_2.matchingMode}",
                "rawColorInterpretation": "{ImageMatchingMultiSfM_2.verboseLevel}",
                "applyDcpMetadata": false,
                "colorProfileDatabase": "{ImageMasking_2.output}",
                "errorOnMissingColorProfile": true,
                "useDCPColorMatrixOnly": true,
                "doWBAfterDemosaicing": false,
                "demosaicingAlgo": "AHD",
                "highlightMode": 0,
                "correlatedColorTemperature": -1.0,
                "lensCorrectionProfileInfo": "{ImageMatching_2.input}",
                "lensCorrectionProfileSearchIgnoreCameraModel": true,
                "storageDataType": "float",
                "exrCompressionMethod": "auto",
                "exrCompressionLevel": "{ImageMatchingMultiSfM_2.maxDescriptors}",
                "jpegCompress": true,
                "jpegQuality": "{ImageMatchingMultiSfM_2.nbMatches}",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outSfMData": "",
                "output": "/data/a b/d12.sfm",
                "outputImages": "/data/a b/d12.sfm/<VIEW_ID>.HSV"
            }
        },
        "ImportAlembic_1": {
            "nodeType": "ImportAlembic",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "751c892fbe2e0845f85a33ea71d10319f74e6794",
            "inputs": {
                "input": "",
                "framerate": 24.0,
                "imageWidth": 1920,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/importedAbc.usda"
            }
        },
        "ImportAlembic_2": {
            "nodeType": "ImportAlembic",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "0750fc46bdd5672c1f81e96b9d9c800eaf8b5eee",
            "inputs": {
                "input": "rel/\u00e91.json",
                "framerate": 2.5,
                "imageWidth": 1,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/importedAbc.usda"
            }
        },
        "ImportAlembic_3": {
            "nodeType": "ImportAlembic",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e6813f5c19077710051cf148e2b339ac78e81bea",
            "inputs": {
                "input": "{ImageMatching_2.input}",
                "framerate": "{ImageProcessing_2.forcedPixelAspectRatio}",
                "imageWidth": "{ImageMatchingMultiSfM_2.minNbImages}",
                "verboseLevel": "{ImageMatching_2.method}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/importedAbc.usda"
            }
        },
        "ImportE57_1": {
            "nodeType": "ImportE57",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "bc104be131ddd01b3bcb46785424c86c8190263c",
            "inputs": {
                "input": [],
                "maxDensity": 0.01,
                "minIntensity": 0.03,
                "maxPointsPerBlock": 5000000,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/inputset.json"
            }
        },
        "ImportE57_2": {
            "nodeType": "ImportE57",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8ad0cef535729d9f6085c20642bbb50a24d6b809",
            "inputs": {
                "input": [
                    "rel/\u00e91.json",
                    ""
                ],
                "maxDensity": 1e+16,
                "minIntensity": 4.5,
                "maxPointsPerBlock": 15,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/inputset.json"
            }
        },
        "ImportE57_3": {
            "nodeType": "ImportE57",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "2aadb2732c59a8c1f438083ea6fb9991e20fe0c7",
            "inputs": {
                "input": "{ImageMatchingMultiSfM_2.featuresFolders}",
                "maxDensity": "{ImageProcessing_2.forcedPixelAspectRatio}",
                "minIntensity": "{ImageProcessing_2.rawExposureAdjust}",
                "maxPointsPerBlock": "{ImageMatchingMultiSfM_2.minNbImages}",
                "verboseLevel": "{ImageMatchingMultiSfM_2.method}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/inputset.json"
            }
        },
        "InputCalibration_1": {
            "nodeType": "InputCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 0
            },
            "uid": "9788c0bb44b88d333c210192d2c62c875f25aff1",
            "inputs": {
                "focalLength": -1.0,
                "lensGridSensorWidth": -1.0,
                "lensGridSensorHeight": -1.0,
                "shotIsCropped": false,
                "shotSensorWidth": -1.0,
                "shotSensorHeight": -1.0
            },
            "internalInputs": {
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "InputCalibration_2": {
            "nodeType": "InputCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 0
            },
            "uid": "d7f980ecdc437ef943f77b8de1a72ea8f64e8f82",
            "inputs": {
                "focalLength": 1e-05,
                "lensGridSensorWidth": 2.5,
                "lensGridSensorHeight": 1e+16,
                "shotIsCropped": true,
                "shotSensorWidth": -1.5,
                "shotSensorHeight": 6.5
            },
            "internalInputs": {
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "InputCalibration_3": {
            "nodeType": "InputCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 0
            },
            "uid": "2adba476021b60b4133886f37515cf26d9075a4f",
            "inputs": {
                "focalLength": "{ImageProcessing_2.forcedPixelAspectRatio}",
                "lensGridSensorWidth": "{ImageProcessing_2.rawExposureAdjust}",
                "lensGridSensorHeight": "{ImageProcessing_2.scaleFactor}",
                "shotIsCropped": "{ImageProcessing_2.reconstructedViewsOnly}",
                "shotSensorWidth": "{ImageProcessing_2.contrast}",
                "shotSensorHeight": "{ImageProcessing_2.correlatedColorTemperature}"
            },
            "internalInputs": {
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "IntrinsicsEditing_1": {
            "nodeType": "IntrinsicsEditing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "80b1832cae883c37101215e945a43a339eb23227",
            "inputs": {
                "input": "",
                "cameraType": "pinhole",
                "intrinsicLocked": "keep",
                "focalLength": -1.0,
                "focalLengthLocked": "keep",
                "pixelAspectRatio": -1.0,
                "pixelAspectRatioLocked": "keep",
                "sensorWidth": -1.0,
                "sensorHeight": -1.0,
                "principalPoint": {
                    "x": -1000000.0,
                    "y": -1000000.0
                },
                "principalPointLocked": "keep",
                "circleCenter": {
                    "x": -1000000.0,
                    "y": -1000000.0
                },
                "circleRadius": -1.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "IntrinsicsEditing_2": {
            "nodeType": "IntrinsicsEditing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a7390e4440c9db6c26c4fb7801406b8ffebc2334",
            "inputs": {
                "input": "rel/\u00e91.json",
                "cameraType": "equirectangular",
                "intrinsicLocked": "keep",
                "focalLength": 4.5,
                "focalLengthLocked": "unlock",
                "pixelAspectRatio": 6.5,
                "pixelAspectRatioLocked": "lock",
                "sensorWidth": 8.5,
                "sensorHeight": 123456.789,
                "principalPoint": {
                    "x": 10.5,
                    "y": 2.5e-07
                },
                "principalPointLocked": "keep",
                "circleCenter": {
                    "x": 1e-05,
                    "y": 14.5
                },
                "circleRadius": 1e+16,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "IntrinsicsEditing_3": {
            "nodeType": "IntrinsicsEditing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b7e5e2a5a846c8967bfe3925b6a26bc81eadcc34",
            "inputs": {
                "input": "{ImportAlembic_2.input}",
                "cameraType": "{ImportAlembic_2.verboseLevel}",
                "intrinsicLocked": "{ImportE57_2.verboseLevel}",
                "focalLength": "{ImportAlembic_2.framerate}",
                "focalLengthLocked": "keep",
                "pixelAspectRatio": "{ImportE57_2.maxDensity}",
                "pixelAspectRatioLocked": "keep",
                "sensorWidth": "{ImportE57_2.minIntensity}",
                "sensorHeight": "{InputCalibration_2.focalLength}",
                "principalPoint": {
                    "x": -1000000.0,
                    "y": -1000000.0
                },
                "principalPointLocked": "keep",
                "circleCenter": {
                    "x": -1000000.0,
                    "y": -1000000.0
                },
                "circleRadius": "{InputCalibration_2.lensGridSensorWidth}",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "IntrinsicsTransforming_1": {
            "nodeType": "IntrinsicsTransforming",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "81a04f8de5cd44faf7e289b8283cd099b4a2e670",
            "inputs": {
                "input": "",
                "inputTracks": "",
                "type": "pinhole",
                "fakeFov": 90.0,
                "scaleFactor": 1.0,
                "correctPrincipalPoint": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda",
                "outputTracks": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "IntrinsicsTransforming_2": {
            "nodeType": "IntrinsicsTransforming",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c369cad3af126a684814c39f69e1faf47328622b",
            "inputs": {
                "input": "rel/\u00e91.json",
                "inputTracks": "",
                "type": "pinhole",
                "fakeFov": 4.5,
                "scaleFactor": -1.5,
                "correctPrincipalPoint": true,
                "verboseLevel": "error"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda",
                "outputTracks": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "IntrinsicsTransforming_3": {
            "nodeType": "IntrinsicsTransforming",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "fd9cea0585d7fd0ff11d19569ed61f697df7ce5e",
            "inputs": {
                "input": "{ImportE57_2.output}",
                "inputTracks": "{IntrinsicsEditing_2.input}",
                "type": "{ImportE57_2.verboseLevel}",
                "fakeFov": "{ImportE57_2.maxDensity}",
                "scaleFactor": "{ImportE57_2.minIntensity}",
                "correctPrincipalPoint": "{InputCalibration_2.shotIsCropped}",
                "verboseLevel": "{IntrinsicsEditing_2.cameraType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda",
                "outputTracks": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "KeyframeSelection_1": {
            "nodeType": "KeyframeSelection",
            "version": "5.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "26898e61e46a533ba9da1a68c2e1497de224db8b",
            "inputs": {
                "inputPaths": [],
                "brands": [],
                "models": [],
                "mmFocals": [],
                "sensorDbPath": "${ALICEVISION_SENSOR_DB}",
                "maskPaths": [],
                "selectionMethod": {
                    "useSmartSelection": true,
                    "regularSelection": {
                        "minFrameStep": 12,
                        "maxFrameStep": 0,
                        "maxNbOutFrames": 0
                    },
                    "smartSelection": {
                        "pxDisplacement": 10.0,
                        "minNbOutFrames": 40,
                        "maxNbOutFrames": 2000,
                        "rescaledWidthSharpness": 720,
                        "rescaledWidthFlow": 720,
                        "sharpnessWindowSize": 200,
                        "flowCellSize": 90,
                        "minBlockSize": 10
                    }
                },
                "renameKeyframes": false,
                "outputExtension": "none",
                "storageDataType": "float",
                "randomSeed": -1,
                "debugOptions": {
                    "debugScores": {
                        "exportScores": false,
                        "csvFilename": "scores.csv",
                        "exportSelectedFrames": false
                    },
                    "opticalFlowVisualisation": {
                        "exportFlowVisualisation": false,
                        "flowVisualisationOnly": false
                    },
                    "skipSharpnessComputation": false,
                    "skipSelection": false
                },
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFolder": "{nodeCacheFolder}",
                "outputSfMDataKeyframes": "{nodeCacheFolder}/keyframes.sfm",
                "outputSfMDataFrames": "{nodeCacheFolder}/frames.sfm"
            }
        },
        "KeyframeSelection_2": {
            "nodeType": "KeyframeSelection",
            "version": "5.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4fbbf76bca7ac8d8b8b320668769c2c66ba86b4a",
            "inputs": {
                "inputPaths": [
                    "rel/\u00e91.json",
                    ""
                ],
                "brands": [
                    "/data/x3",
                    "/data/a b/d4.sfm"
                ],
                "models": [
                    "rel/\u00e95.json",
                    ""
                ],
                "mmFocals": [
                    0.30000000000000004,
                    8.5
                ],
                "sensorDbPath": "rel/\u00e99.json",
                "maskPaths": [
                    "",
                    "/data/x11"
                ],
                "selectionMethod": {
                    "useSmartSelection": false,
                    "regularSelection": {
                        "minFrameStep": 71,
                        "maxFrameStep": 78,
                        "maxNbOutFrames": 85
                    },
                    "smartSelection": {
                        "pxDisplacement": 16.5,
                        "minNbOutFrames": 99,
                        "maxNbOutFrames": 106,
                        "rescaledWidthSharpness": 113,
                        "rescaledWidthFlow": 120,
                        "sharpnessWindowSize": 127,
                        "flowCellSize": 134,
                        "minBlockSize": 141
                    }
                },
                "renameKeyframes": true,
                "outputExtension": "exr",
                "storageDataType": "halfFinite",
                "randomSeed": 169,
                "debugOptions": {
                    "debugScores": {
                        "exportScores": true,
                        "csvFilename": "it's \"29\"",
                        "exportSelectedFrames": true
                    },
                    "opticalFlowVisualisation": {
                        "exportFlowVisualisation": true,
                        "flowVisualisationOnly": true
                    },
                    "skipSharpnessComputation": true,
                    "skipSelection": true
                },
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFolder": "{nodeCacheFolder}",
                "outputSfMDataKeyframes": "{nodeCacheFolder}/keyframes.sfm",
                "outputSfMDataFrames": "{nodeCacheFolder}/frames.sfm"
            }
        },
        "KeyframeSelection_3": {
            "nodeType": "KeyframeSelection",
            "version": "5.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "fe56dd5085b6b2e9db9f6ff0e3afaf4dc88d288e",
            "inputs": {
                "inputPaths": [
                    "{IntrinsicsTransforming_2.outputTracks}"
                ],
                "brands": [
                    "{IntrinsicsTransforming_2.outputTracks}"
                ],
                "models": [
                    "{IntrinsicsTransforming_2.outputTracks}"
                ],
                "mmFocals": [
                    "{IntrinsicsTransforming_2.scaleFactor}"
                ],
                "sensorDbPath": "{IntrinsicsEditing_2.input}",
                "maskPaths": [
                    "{IntrinsicsTransforming_2.outputTracks}"
                ],
                "selectionMethod": {
                    "useSmartSelection": true,
                    "regularSelection": {
                        "minFrameStep": 12,
                        "maxFrameStep": 0,
                        "maxNbOutFrames": 0
                    },
                    "smartSelection": {
                        "pxDisplacement": 10.0,
                        "minNbOutFrames": 40,
                        "maxNbOutFrames": 2000,
                        "rescaledWidthSharpness": 720,
                        "rescaledWidthFlow": 720,
                        "sharpnessWindowSize": 200,
                        "flowCellSize": 90,
                        "minBlockSize": 10
                    }
                },
                "renameKeyframes": "{InputCalibration_2.shotIsCropped}",
                "outputExtension": "{IntrinsicsEditing_2.cameraType}",
                "storageDataType": "{IntrinsicsEditing_2.intrinsicLocked}",
                "randomSeed": -1,
                "debugOptions": {
                    "debugScores": {
                        "exportScores": false,
                        "csvFilename": "scores.csv",
                        "exportSelectedFrames": false
                    },
                    "opticalFlowVisualisation": {
                        "exportFlowVisualisation": false,
                        "flowVisualisationOnly": false
                    },
                    "skipSharpnessComputation": false,
                    "skipSelection": false
                },
                "verboseLevel": "{IntrinsicsEditing_2.focalLengthLocked}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFolder": "{nodeCacheFolder}",
                "outputSfMDataKeyframes": "{nodeCacheFolder}/keyframes.sfm",
                "outputSfMDataFrames": "{nodeCacheFolder}/frames.sfm"
            }
        },
        "LdrToHdrCalibration_1": {
            "nodeType": "LdrToHdrCalibration",
            "version": "3.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ff7b02b22201872940a0f1f57cd06447c4dc724a",
            "inputs": {
                "input": "",
                "samples": "",
                "userNbBrackets": 0,
                "nbBrackets": 0,
                "byPass": false,
                "calibrationMethod": "auto",
                "calibrationWeight": "default",
                "channelQuantizationPower": 10,
                "workingColorSpace": "AUTO",
                "maxTotalPoints": 1000000,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "response": "{nodeCacheFolder}/response_<INTRINSIC_ID>.csv",
                "luminanceStatistics": "{nodeCacheFolder}/luminanceStatistics_<INTRINSIC_ID>.txt"
            }
        },
        "LdrToHdrCalibration_2": {
            "nodeType": "LdrToHdrCalibration",
            "version": "3.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "f069762d82a5c56cc15e862b3b558fbf20108c9f",
            "inputs": {
                "input": "rel/\u00e91.json",
                "samples": "",
                "userNbBrackets": 1,
                "nbBrackets": 8,
                "byPass": true,
                "calibrationMethod": "linear",
                "calibrationWeight": "plateau",
                "channelQuantizationPower": 36,
                "workingColorSpace": "ARRI LogC4",
                "maxTotalPoints": 50,
                "randomSeed": 57,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "response": "{nodeCacheFolder}/response_<INTRINSIC_ID>.csv",
                "luminanceStatistics": "{nodeCacheFolder}/luminanceStatistics_<INTRINSIC_ID>.txt"
            }
        },
        "LdrToHdrCalibration_3": {
            "nodeType": "LdrToHdrCalibration",
            "version": "3.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "678548c7c75f58c31e02497461bf4db55e5666fa",
            "inputs": {
                "input": "{IntrinsicsEditing_2.input}",
                "samples": "{IntrinsicsEditing_2.output}",
                "userNbBrackets": "{KeyframeSelection_2.randomSeed}",
                "nbBrackets": 0,
                "byPass": "{IntrinsicsTransforming_2.correctPrincipalPoint}",
                "calibrationMethod": "{IntrinsicsEditing_2.cameraType}",
                "calibrationWeight": "{IntrinsicsEditing_2.intrinsicLocked}",
                "channelQuantizationPower": 10,
                "workingColorSpace": "{IntrinsicsEditing_2.focalLengthLocked}",
                "maxTotalPoints": 1000000,
                "randomSeed": 5489,
                "verboseLevel": "{IntrinsicsEditing_2.pixelAspectRatioLocked}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "response": "{nodeCacheFolder}/response_<INTRINSIC_ID>.csv",
                "luminanceStatistics": "{nodeCacheFolder}/luminanceStatistics_<INTRINSIC_ID>.txt"
            }
        },
        "LdrToHdrMerge_1": {
            "nodeType": "LdrToHdrMerge",
            "version": "4.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 2,
                "size": 0,
                "split": 0
            },
            "uid": "7914d14d9c8ca458a72e7dc1efc6686fc19477a2",
            "inputs": {
                "input": "",
                "response": "",
                "luminanceStatistics": "",
                "userNbBrackets": 0,
                "nbBrackets": 0,
                "offsetRefBracketIndexEnabled": false,
                "offsetRefBracketIndex": 1,
                "meanTargetedLumaForMerging": 0.4,
                "minSignificantValue": 0.05,
                "maxSignificantValue": 0.995,
                "computeLightMasks": false,
                "byPass": false,
                "keepSourceImageName": false,
                "fusionWeight": "gaussian",
                "channelQuantizationPower": 10,
                "workingColorSpace": "AUTO",
                "enableHighlight": false,
                "highlightCorrectionFactor": 1.0,
                "highlightTargetLux": 120000.0,
                "storageDataType": "float",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFolder": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "LdrToHdrMerge_2": {
            "nodeType": "LdrToHdrMerge",
            "version": "4.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 2,
                "size": 0,
                "split": 0
            },
            "uid": "617e9b3e034a56266dfb794fb5f813a134f418dc",
            "inputs": {
                "input": "rel/\u00e91.json",
                "response": "",
                "luminanceStatistics": "/data/x3",
                "userNbBrackets": 8,
                "nbBrackets": 15,
                "offsetRefBracketIndexEnabled": true,
                "offsetRefBracketIndex": 29,
                "meanTargetedLumaForMerging": 8.5,
                "minSignificantValue": 123456.789,
                "maxSignificantValue": 10.5,
                "computeLightMasks": true,
                "byPass": true,
                "keepSourceImageName": true,
                "fusionWeight": "plateau",
                "channelQuantizationPower": 85,
                "workingColorSpace": "V-Log V-Gamut",
                "enableHighlight": true,
                "highlightCorrectionFactor": 18.5,
                "highlightTargetLux": 0.30000000000000004,
                "storageDataType": "float",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFolder": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "LdrToHdrMerge_3": {
            "nodeType": "LdrToHdrMerge",
            "version": "4.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 2,
                "size": 0,
                "split": 0
            },
            "uid": "e0fb510911f48cc88a4b9262a71995ad57c54f13",
            "inputs": {
                "input": "{IntrinsicsTransforming_2.input}",
                "response": "{IntrinsicsTransforming_2.inputTracks}",
                "luminanceStatistics": "{IntrinsicsTransforming_2.output}",
                "userNbBrackets": "{KeyframeSelection_2.randomSeed}",
                "nbBrackets": "{LdrToHdrCalibration_2.userNbBrackets}",
                "offsetRefBracketIndexEnabled": "{IntrinsicsTransforming_2.correctPrincipalPoint}",
                "offsetRefBracketIndex": "{LdrToHdrCalibration_2.nbBrackets}",
                "meanTargetedLumaForMerging": "{IntrinsicsTransforming_2.fakeFov}",
                "minSignificantValue": "{IntrinsicsTransforming_2.scaleFactor}",
                "maxSignificantValue": 0.995,
                "computeLightMasks": "{KeyframeSelection_2.renameKeyframes}",
                "byPass": "{LdrToHdrCalibration_2.byPass}",
                "keepSourceImageName": false,
                "fusionWeight": "{IntrinsicsTransforming_2.type}",
                "channelQuantizationPower": "{LdrToHdrCalibration_2.randomSeed}",
                "workingColorSpace": "{IntrinsicsTransforming_2.verboseLevel}",
                "enableHighlight": false,
                "highlightCorrectionFactor": 1.0,
                "highlightTargetLux": 120000.0,
                "storageDataType": "{KeyframeSelection_2.outputExtension}",
                "verboseLevel": "{KeyframeSelection_2.storageDataType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFolder": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "LdrToHdrSampling_1": {
            "nodeType": "LdrToHdrSampling",
            "version": "4.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 2,
                "size": 0,
                "split": 0
            },
            "uid": "02f730d2614524b7c2015cc91913c0536810f88d",
            "inputs": {
                "input": "",
                "userNbBrackets": 0,
                "nbBrackets": 0,
                "byPass": false,
                "calibrationMethod": "auto",
                "channelQuantizationPower": 10,
                "workingColorSpace": "AUTO",
                "blockSize": 256,
                "radius": 5,
                "maxCountSample": 200,
                "debug": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "LdrToHdrSampling_2": {
            "nodeType": "LdrToHdrSampling",
            "version": "4.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 2,
                "size": 0,
                "split": 0
            },
            "uid": "e79de179ce59806c2f3eb012b6e01e2e8ab103b2",
            "inputs": {
                "input": "rel/\u00e91.json",
                "userNbBrackets": -6,
                "nbBrackets": 1,
                "byPass": true,
                "calibrationMethod": "auto",
                "channelQuantizationPower": 22,
                "workingColorSpace": "ARRI LogC3 (EI800)",
                "blockSize": 36,
                "radius": 43,
                "maxCountSample": 50,
                "debug": true,
                "randomSeed": 64,
                "verboseLevel": "error"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "LdrToHdrSampling_3": {
            "nodeType": "LdrToHdrSampling",
            "version": "4.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 2,
                "size": 0,
                "split": 0
            },
            "uid": "a2f4bd3cd5219823e2ff5e4860ba37164fda418e",
            "inputs": {
                "input": "{KeyframeSelection_2.sensorDbPath}",
                "userNbBrackets": "{KeyframeSelection_2.randomSeed}",
                "nbBrackets": "{LdrToHdrCalibration_2.userNbBrackets}",
                "byPass": "{KeyframeSelection_2.renameKeyframes}",
                "calibrationMethod": "{KeyframeSelection_2.outputExtension}",
                "channelQuantizationPower": "{LdrToHdrCalibration_2.nbBrackets}",
                "workingColorSpace": "{KeyframeSelection_2.storageDataType}",
                "blockSize": "{LdrToHdrCalibration_2.randomSeed}",
                "radius": "{LdrToHdrMerge_2.userNbBrackets}",
                "maxCountSample": "{LdrToHdrMerge_2.nbBrackets}",
                "debug": "{LdrToHdrCalibration_2.byPass}",
                "randomSeed": "{LdrToHdrMerge_2.offsetRefBracketIndex}",
                "verboseLevel": "{KeyframeSelection_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "LidarDecimating_1": {
            "nodeType": "LidarDecimating",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 1,
                "size": 0,
                "split": 0
            },
            "uid": "e79205c4faa6711b4cd494323e418819fcf5f213",
            "inputs": {
                "input": "",
                "errorLimit": 0.001,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputJson": "{nodeCacheFolder}/scene.json"
            }
        },
        "LidarDecimating_2": {
            "nodeType": "LidarDecimating",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 1,
                "size": 0,
                "split": 0
            },
            "uid": "a64804cb806314afb04ee545ebf71ed41bb81962",
            "inputs": {
                "input": "rel/\u00e91.json",
                "errorLimit": 2.5,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputJson": "{nodeCacheFolder}/scene.json"
            }
        },
        "LidarDecimating_3": {
            "nodeType": "LidarDecimating",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 1,
                "size": 0,
                "split": 0
            },
            "uid": "f83c47862e788021ed0d59479da7aa14fc0bcaf4",
            "inputs": {
                "input": "{LdrToHdrCalibration_2.input}",
                "errorLimit": "{LdrToHdrMerge_2.minSignificantValue}",
                "verboseLevel": "{LdrToHdrCalibration_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputJson": "{nodeCacheFolder}/scene.json"
            }
        },
        "LidarMerging_1": {
            "nodeType": "LidarMerging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8bb88cd6ad662997f38759ed2b753cfcc72e61e2",
            "inputs": {
                "input": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/output.obj"
            }
        },
        "LidarMerging_2": {
            "nodeType": "LidarMerging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ad825e869ba4e4f364189ad8ba6a7f5f3f4ee812",
            "inputs": {
                "input": "rel/\u00e91.json",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/output.obj"
            }
        },
        "LidarMerging_3": {
            "nodeType": "LidarMerging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e1439d2dcbb47281ed66a55fc865a48d9c823df0",
            "inputs": {
                "input": "{LdrToHdrMerge_2.input}",
                "verboseLevel": "{LdrToHdrMerge_2.storageDataType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/output.obj"
            }
        },
        "LidarMeshing_1": {
            "nodeType": "LidarMeshing",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 1,
                "size": 0,
                "split": 0
            },
            "uid": "e37217022376632bed190b56526c326c461e7b32",
            "inputs": {
                "input": "",
                "useBoundingBox": false,
                "boundingBox": {
                    "bboxTranslation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxRotation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxScale": {
                        "x": 1.0,
                        "y": 1.0,
                        "z": 1.0
                    }
                },
                "randomSeed": -1,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputJson": "{nodeCacheFolder}/scene.json"
            }
        },
        "LidarMeshing_2": {
            "nodeType": "LidarMeshing",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 1,
                "size": 0,
                "split": 0
            },
            "uid": "2adbd9f9f9baa8ad98718ec6ac010df795a7f1ef",
            "inputs": {
                "input": "rel/\u00e91.json",
                "useBoundingBox": true,
                "boundingBox": {
                    "bboxTranslation": {
                        "x": 1e+16,
                        "y": 4.5,
                        "z": -1.5
                    },
                    "bboxRotation": {
                        "x": 6.5,
                        "y": 0.30000000000000004,
                        "z": 8.5
                    },
                    "bboxScale": {
                        "x": 123456.789,
                        "y": 10.5,
                        "z": 2.5e-07
                    }
                },
                "randomSeed": 64,
                "verboseLevel": "error"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputJson": "{nodeCacheFolder}/scene.json"
            }
        },
        "LidarMeshing_3": {
            "nodeType": "LidarMeshing",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 1,
                "size": 0,
                "split": 0
            },
            "uid": "942ab41a1da8dddde775a630ea2cc1cc78262ee5",
            "inputs": {
                "input": "{LdrToHdrSampling_2.input}",
                "useBoundingBox": false,
                "boundingBox": {
                    "bboxTranslation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxRotation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxScale": {
                        "x": 1.0,
                        "y": 1.0,
                        "z": 1.0
                    }
                },
                "randomSeed": "{LdrToHdrSampling_2.userNbBrackets}",
                "verboseLevel": "{LdrToHdrSampling_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputJson": "{nodeCacheFolder}/scene.json"
            }
        },
        "LightingCalibration_1": {
            "nodeType": "LightingCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "99f284eb57eccc9d718b88a61b9e9113d99cc470",
            "inputs": {
                "inputPath": "",
                "inputDetection": "",
                "saveAsModel": false,
                "ellipticEstimation": false,
                "method": "brightestPoint",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFile": "{nodeCacheFolder}/lights.json",
                "lightingEstimationVisualization": "{nodeCacheFolder}/<FILESTEM>_{methodValue}.png"
            }
        },
        "LightingCalibration_2": {
            "nodeType": "LightingCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ff4f9e17eeb496a52317bb69d4aed56a36a76d2e",
            "inputs": {
                "inputPath": "rel/\u00e91.json",
                "inputDetection": "",
                "saveAsModel": true,
                "ellipticEstimation": true,
                "method": "SH",
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFile": "{nodeCacheFolder}/lights.json",
                "lightingEstimationVisualization": "{nodeCacheFolder}/<FILESTEM>_{methodValue}.png"
            }
        },
        "LightingCalibration_3": {
            "nodeType": "LightingCalibration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "455a4a9e9bc7b2aca618ff37bc8e0735ff80840b",
            "inputs": {
                "inputPath": "{LidarDecimating_2.input}",
                "inputDetection": "{LidarDecimating_2.output}",
                "saveAsModel": "{LidarMeshing_2.useBoundingBox}",
                "ellipticEstimation": false,
                "method": "{LidarDecimating_2.verboseLevel}",
                "verboseLevel": "{LidarMerging_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputFile": "{nodeCacheFolder}/lights.json",
                "lightingEstimationVisualization": "{nodeCacheFolder}/<FILESTEM>_{methodValue}.png"
            }
        },
        "LightingEstimation_1": {
            "nodeType": "LightingEstimation",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "cd84542fe650bfb66779cc1179dba4291ef3b3fc",
            "inputs": {
                "input": "",
                "depthMapsFilterFolder": "",
                "imagesFolder": "",
                "lightingEstimationMode": "global",
                "lightingColor": "RGB",
                "albedoEstimationName": "constant",
                "albedoEstimationFilterSize": 3,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "LightingEstimation_2": {
            "nodeType": "LightingEstimation",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "008769583b1dee4801874160e4937f5022651efa",
            "inputs": {
                "input": "rel/\u00e91.json",
                "depthMapsFilterFolder": "",
                "imagesFolder": "/data/x3",
                "lightingEstimationMode": "global",
                "lightingColor": "Luminance",
                "albedoEstimationName": "median_filter",
                "albedoEstimationFilterSize": 29,
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "LightingEstimation_3": {
            "nodeType": "LightingEstimation",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "76258c91047d7dc88953a5a6000c743f87e82401",
            "inputs": {
                "input": "{LidarMerging_2.input}",
                "depthMapsFilterFolder": "{LidarMerging_2.output}",
                "imagesFolder": "{LidarMeshing_2.input}",
                "lightingEstimationMode": "{LidarMerging_2.verboseLevel}",
                "lightingColor": "{LidarMeshing_2.verboseLevel}",
                "albedoEstimationName": "{LightingCalibration_2.method}",
                "albedoEstimationFilterSize": "{LidarMeshing_2.randomSeed}",
                "verboseLevel": "{LightingCalibration_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ListImages_1": {
            "nodeType": "ListImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "80e1712a34b82f66a48975084bf611f69c9873ea",
            "inputs": {
                "input": [],
                "isSequence": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "ListImages_2": {
            "nodeType": "ListImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ed6d54eea0cd301d7c08fbbdd4a994a0b6e29997",
            "inputs": {
                "input": [
                    "rel/\u00e91.json",
                    ""
                ],
                "isSequence": true,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "ListImages_3": {
            "nodeType": "ListImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "037ad7cf506a7a61493ac45846532042cf06e929",
            "inputs": {
                "input": [
                    "{LightingEstimation_2.output}"
                ],
                "isSequence": "{LidarMeshing_2.useBoundingBox}",
                "verboseLevel": "{LidarMeshing_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "MaskEroding_1": {
            "nodeType": "MaskEroding",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 50,
                "size": 0,
                "split": 0
            },
            "uid": "3c588a638508e2413493d418231d9a5561b0ccb5",
            "inputs": {
                "input": "",
                "radius": 5,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "masks": "{nodeCacheFolder}/*.exr"
            }
        },
        "MaskEroding_2": {
            "nodeType": "MaskEroding",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 50,
                "size": 0,
                "split": 0
            },
            "uid": "4f67fd4007f5ea485663f744088ea0ee1f401f46",
            "inputs": {
                "input": "rel/\u00e91.json",
                "radius": -6,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "masks": "{nodeCacheFolder}/*.exr"
            }
        },
        "MaskEroding_3": {
            "nodeType": "MaskEroding",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 50,
                "size": 0,
                "split": 0
            },
            "uid": "2ed76b50ed5a698233a7b9f0dbd9dad42d66b48c",
            "inputs": {
                "input": "{LightingCalibration_2.inputPath}",
                "radius": "{LightingEstimation_2.albedoEstimationFilterSize}",
                "verboseLevel": "{LightingCalibration_2.method}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "masks": "{nodeCacheFolder}/*.exr"
            }
        },
        "MaskProcessing_1": {
            "nodeType": "MaskProcessing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9c36d2f8550b8b1e1467c633c13511baecc1e25b",
            "inputs": {
                "inputs": [],
                "operator": "and",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "masks": "{nodeCacheFolder}/*.exr"
            }
        },
        "MaskProcessing_2": {
            "nodeType": "MaskProcessing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "932998c39cfc72e905a3afa1b1c69ce5e8b3fdd0",
            "inputs": {
                "inputs": [
                    "rel/\u00e91.json",
                    ""
                ],
                "operator": "or",
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "masks": "{nodeCacheFolder}/*.exr"
            }
        },
        "MaskProcessing_3": {
            "nodeType": "MaskProcessing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5534a9e1b5def52e7f3916142b6e0563df9e9229",
            "inputs": {
                "inputs": "{ListImages_2.input}",
                "operator": "{LightingEstimation_2.lightingEstimationMode}",
                "verboseLevel": "{LightingEstimation_2.lightingColor}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "masks": "{nodeCacheFolder}/*.exr"
            }
        },
        "MaskRandomApplying_1": {
            "nodeType": "MaskRandomApplying",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "02ce0e6a0d12c88da2ea579c61f4adc9b99fa123",
            "inputs": {
                "input": "",
                "masks": "",
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputSfmData": "{nodeCacheFolder}/sfmData.usda",
                "outputDirectory": "{nodeCacheFolder}"
            }
        },
        "MaskRandomApplying_2": {
            "nodeType": "MaskRandomApplying",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "0599295ba75c09a784975b2dde0072cd97e1aa67",
            "inputs": {
                "input": "rel/\u00e91.json",
                "masks": "",
                "randomSeed": 1,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputSfmData": "{nodeCacheFolder}/sfmData.usda",
                "outputDirectory": "{nodeCacheFolder}"
            }
        },
        "MaskRandomApplying_3": {
            "nodeType": "MaskRandomApplying",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e0b64f39faf46ae4b33313b580137408c3a19b47",
            "inputs": {
                "input": "{ListImages_2.output}",
                "masks": "{MaskEroding_2.input}",
                "randomSeed": "{MaskEroding_2.radius}",
                "verboseLevel": "{ListImages_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputSfmData": "{nodeCacheFolder}/sfmData.usda",
                "outputDirectory": "{nodeCacheFolder}"
            }
        },
        "MergeMeshes_1": {
            "nodeType": "MergeMeshes",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "53f02d3b968531500c771aaa19fdfc2a7ab90510",
            "inputs": {
                "inputFirstMesh": "",
                "inputSecondMesh": "",
                "mergeOperation": "boolean_union",
                "preProcess": true,
                "postProcess": true,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.stl"
            }
        },
        "MergeMeshes_2": {
            "nodeType": "MergeMeshes",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1df8490050c84aa34875d7f6bf2042e80bb955d7",
            "inputs": {
                "inputFirstMesh": "rel/\u00e91.json",
                "inputSecondMesh": "",
                "mergeOperation": "boolean_union",
                "preProcess": false,
                "postProcess": false,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.stl"
            }
        },
        "MergeMeshes_3": {
            "nodeType": "MergeMeshes",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3724c2b533d330b3508249cdbb02d2bd8e654d27",
            "inputs": {
                "inputFirstMesh": "{MaskEroding_2.input}",
                "inputSecondMesh": "{MaskEroding_2.output}",
                "mergeOperation": "{MaskEroding_2.verboseLevel}",
                "preProcess": true,
                "postProcess": true,
                "verboseLevel": "{MaskProcessing_2.operator}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.stl"
            }
        },
        "MeshDecimate_1": {
            "nodeType": "MeshDecimate",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b0e63a066e59ac4abb7ecce3d257d8247a977819",
            "inputs": {
                "input": "",
                "simplificationFactor": 0.5,
                "nbVertices": 0,
                "minVertices": 0,
                "maxVertices": 0,
                "flipNormals": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshDecimate_2": {
            "nodeType": "MeshDecimate",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "86aff74527035f60614b0b8f70dcef1b3ad83d78",
            "inputs": {
                "input": "rel/\u00e91.json",
                "simplificationFactor": 2.5,
                "nbVertices": 1,
                "minVertices": 8,
                "maxVertices": 15,
                "flipNormals": true,
                "verboseLevel": "error"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshDecimate_3": {
            "nodeType": "MeshDecimate",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "651d2f9f6f098d319b105834c3963986508b2753",
            "inputs": {
                "input": "{MaskProcessing_2.output}",
                "simplificationFactor": 0.5,
                "nbVertices": "{MaskRandomApplying_2.randomSeed}",
                "minVertices": 0,
                "maxVertices": 0,
                "flipNormals": "{MergeMeshes_2.preProcess}",
                "verboseLevel": "{MaskProcessing_2.operator}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshDenoising_1": {
            "nodeType": "MeshDenoising",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "77c2631d3e9e417a7053e68bd0004e9f08475d8d",
            "inputs": {
                "input": "",
                "denoisingIterations": 5,
                "meshUpdateClosenessWeight": 0.001,
                "lambda": 2.0,
                "eta": 1.5,
                "mu": 1.5,
                "nu": 0.3,
                "meshUpdateMethod": 0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshDenoising_2": {
            "nodeType": "MeshDenoising",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "de7d5338fb0edb69ed0452b66c1d8566fc7f2852",
            "inputs": {
                "input": "rel/\u00e91.json",
                "denoisingIterations": -6,
                "meshUpdateClosenessWeight": 1e+16,
                "lambda": 4.5,
                "eta": -1.5,
                "mu": 6.5,
                "nu": 0.30000000000000004,
                "meshUpdateMethod": 0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshDenoising_3": {
            "nodeType": "MeshDenoising",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1aaf67a5bac9b4dabf01ebf644ac65e2437dbb44",
            "inputs": {
                "input": "{MaskRandomApplying_2.input}",
                "denoisingIterations": "{MaskRandomApplying_2.randomSeed}",
                "meshUpdateClosenessWeight": "{MeshDecimate_2.simplificationFactor}",
                "lambda": 2.0,
                "eta": 1.5,
                "mu": 1.5,
                "nu": 0.3,
                "meshUpdateMethod": "{MaskRandomApplying_2.verboseLevel}",
                "verboseLevel": "{MergeMeshes_2.mergeOperation}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshFiltering_1": {
            "nodeType": "MeshFiltering",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a685b0226c90c6f957fd628fe9c534d738d72740",
            "inputs": {
                "inputMesh": "",
                "outputMeshFileType": "obj",
                "keepLargestMeshOnly": false,
                "smoothingSubset": "all",
                "smoothingBoundariesNeighbours": 0,
                "smoothingIterations": 5,
                "smoothingLambda": 1.0,
                "filteringSubset": "all",
                "filteringIterations": 1,
                "filterLargeTrianglesFactor": 60.0,
                "filterTrianglesRatio": 0.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshFiltering_2": {
            "nodeType": "MeshFiltering",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8e7bd7c81591473b9ff5246e07cbfac89980cd88",
            "inputs": {
                "inputMesh": "rel/\u00e91.json",
                "outputMeshFileType": "fbx",
                "keepLargestMeshOnly": true,
                "smoothingSubset": "surface_boundaries",
                "smoothingBoundariesNeighbours": 15,
                "smoothingIterations": 22,
                "smoothingLambda": 0.30000000000000004,
                "filteringSubset": "surface_inner_part",
                "filteringIterations": 43,
                "filterLargeTrianglesFactor": 10.5,
                "filterTrianglesRatio": 2.5e-07,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshFiltering_3": {
            "nodeType": "MeshFiltering",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9f30ea49ba3b80982a36cf1f688ae7a14cde296a",
            "inputs": {
                "inputMesh": "{MergeMeshes_2.inputFirstMesh}",
                "outputMeshFileType": "{MergeMeshes_2.mergeOperation}",
                "keepLargestMeshOnly": "{MergeMeshes_2.preProcess}",
                "smoothingSubset": "{MergeMeshes_2.verboseLevel}",
                "smoothingBoundariesNeighbours": "{MeshDecimate_2.nbVertices}",
                "smoothingIterations": "{MeshDecimate_2.minVertices}",
                "smoothingLambda": "{MeshDecimate_2.simplificationFactor}",
                "filteringSubset": "{MeshDecimate_2.verboseLevel}",
                "filteringIterations": "{MeshDecimate_2.maxVertices}",
                "filterLargeTrianglesFactor": "{MeshDenoising_2.meshUpdateClosenessWeight}",
                "filterTrianglesRatio": "{MeshDenoising_2.lambda}",
                "verboseLevel": "{MeshDenoising_2.meshUpdateMethod}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshMasking_1": {
            "nodeType": "MeshMasking",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9a65c509c3c0f94e5966b21f9ed7e37a744702b6",
            "inputs": {
                "input": "",
                "inputMesh": "",
                "outputMeshFileType": "obj",
                "masksFolders": [],
                "maskExtension": "png",
                "threshold": 1,
                "smoothBoundary": false,
                "invert": false,
                "undistortMasks": false,
                "usePointsVisibilities": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshMasking_2": {
            "nodeType": "MeshMasking",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "d974c38fcfed8e09008f9cefa637921d97346732",
            "inputs": {
                "input": "rel/\u00e91.json",
                "inputMesh": "",
                "outputMeshFileType": "stl",
                "masksFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "maskExtension": "exr",
                "threshold": 29,
                "smoothBoundary": true,
                "invert": true,
                "undistortMasks": true,
                "usePointsVisibilities": true,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshMasking_3": {
            "nodeType": "MeshMasking",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9ddc98ee047eaa0d24d41cf6c9997166bbbc1d1f",
            "inputs": {
                "input": "{MeshDecimate_2.input}",
                "inputMesh": "{MeshDecimate_2.output}",
                "outputMeshFileType": "{MeshDecimate_2.verboseLevel}",
                "masksFolders": [
                    "{MeshFiltering_2.outputMesh}"
                ],
                "maskExtension": "{MeshDenoising_2.meshUpdateMethod}",
                "threshold": "{MeshDecimate_2.nbVertices}",
                "smoothBoundary": "{MeshDecimate_2.flipNormals}",
                "invert": "{MeshFiltering_2.keepLargestMeshOnly}",
                "undistortMasks": false,
                "usePointsVisibilities": false,
                "verboseLevel": "{MeshDenoising_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshRemoveUnseenFaces_1": {
            "nodeType": "MeshRemoveUnseenFaces",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "7f241cd1ea3a56c052011148d5614c584f313658",
            "inputs": {
                "input": "",
                "inputMesh": "",
                "outputMeshFileType": "obj",
                "minObservations": 1,
                "minVertices": 3,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshRemoveUnseenFaces_2": {
            "nodeType": "MeshRemoveUnseenFaces",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1480abfade1854cd90de43c2398a2f0f6b357f60",
            "inputs": {
                "input": "rel/\u00e91.json",
                "inputMesh": "",
                "outputMeshFileType": "stl",
                "minObservations": 8,
                "minVertices": 15,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshRemoveUnseenFaces_3": {
            "nodeType": "MeshRemoveUnseenFaces",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5f4306b4b0e54f7757d75ce13538b4404b7df125",
            "inputs": {
                "input": "{MeshDenoising_2.input}",
                "inputMesh": "{MeshDenoising_2.output}",
                "outputMeshFileType": "{MeshDenoising_2.meshUpdateMethod}",
                "minObservations": "{MeshDenoising_2.denoisingIterations}",
                "minVertices": "{MeshFiltering_2.smoothingBoundariesNeighbours}",
                "verboseLevel": "{MeshDenoising_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "MeshResampling_1": {
            "nodeType": "MeshResampling",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8597df25bbc43e76f24bae75cbb82b59b004922f",
            "inputs": {
                "input": "",
                "simplificationFactor": 0.5,
                "nbVertices": 0,
                "minVertices": 0,
                "maxVertices": 0,
                "nbLloydIter": 40,
                "flipNormals": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshResampling_2": {
            "nodeType": "MeshResampling",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "7d69ed3c4720bdc712f0094b15d3f9faac3ffe7f",
            "inputs": {
                "input": "rel/\u00e91.json",
                "simplificationFactor": 2.5,
                "nbVertices": 1,
                "minVertices": 8,
                "maxVertices": 15,
                "nbLloydIter": 22,
                "flipNormals": true,
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshResampling_3": {
            "nodeType": "MeshResampling",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "14aa79f8691c557f766ccbdbc09cb58b84cdd210",
            "inputs": {
                "input": "{MeshFiltering_2.inputMesh}",
                "simplificationFactor": "{MeshFiltering_2.smoothingLambda}",
                "nbVertices": "{MeshFiltering_2.smoothingBoundariesNeighbours}",
                "minVertices": "{MeshFiltering_2.smoothingIterations}",
                "maxVertices": "{MeshFiltering_2.filteringIterations}",
                "nbLloydIter": "{MeshMasking_2.threshold}",
                "flipNormals": "{MeshFiltering_2.keepLargestMeshOnly}",
                "verboseLevel": "{MeshFiltering_2.outputMeshFileType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/mesh.obj"
            }
        },
        "MeshResection_1": {
            "nodeType": "MeshResection",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b3018777c34c99b4f41ab292e05de6e875e87dd7",
            "inputs": {
                "input": "",
                "mesh": "",
                "observations": [],
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "json": "{nodeCacheFolder}/output.json",
                "output": "{nodeCacheFolder}/output.usda"
            }
        },
        "MeshResection_2": {
            "nodeType": "MeshResection",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "95b40deffaa82b6f6dc97504a4bba6c70c73179f",
            "inputs": {
                "input": "rel/\u00e91.json",
                "mesh": "",
                "observations": [
                    {
                        "userName": "",
                        "userColor": "{no such}4",
                        "geometry": {
                            "X": {},
                            "Y": {},
                            "Z": {},
                            "x": {},
                            "y": {},
                            "ex": {},
                            "ey": {},
                            "picked3d": {},
                            "picked2d": {}
                        }
                    },
                    {
                        "userName": "{5",
                        "userColor": "x y 6",
                        "geometry": {
                            "X": {},
                            "Y": {},
                            "Z": {},
                            "x": {},
                            "y": {},
                            "ex": {},
                            "ey": {},
                            "picked3d": {},
                            "picked2d": {}
                        }
                    }
                ],
                "verboseLevel": "error"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "json": "{nodeCacheFolder}/output.json",
                "output": "{nodeCacheFolder}/output.usda"
            }
        },
        "MeshResection_3": {
            "nodeType": "MeshResection",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "dacfdfebbdc286be08afb8e709edda955836fb9a",
            "inputs": {
                "input": "{MeshMasking_2.input}",
                "mesh": "{MeshMasking_2.inputMesh}",
                "observations": [],
                "verboseLevel": "{MeshMasking_2.outputMeshFileType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "json": "{nodeCacheFolder}/output.json",
                "output": "{nodeCacheFolder}/output.usda"
            }
        },
        "MeshResection_4": {
            "nodeType": "MeshResection",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "84dd1139ab903dda3025265d5aa487b48890738a",
            "inputs": {
                "input": "",
                "mesh": "",
                "observations": [
                    {
                        "userName": "",
                        "userColor": "#2a82da",
                        "geometry": {
                            "X": {
                                "10": 1e+16,
                                "9": -1.5
                            },
                            "Y": {
                                "10": 0.30000000000000004,
                                "9": 123456.789
                            },
                            "Z": {
                                "10": 2.5e-07,
                                "9": 1e-05
                            },
                            "x": {
                                "10": 1e+16,
                                "9": -1.5
                            },
                            "y": {
                                "10": 0.30000000000000004,
                                "9": 123456.789
                            },
                            "ex": {
                                "10": 2.5e-07,
                                "9": 1e-05
                            },
                            "ey": {
                                "10": 1e+16,
                                "9": -1.5
                            },
                            "picked3d": {
                                "10": true,
                                "9": false
                            },
                            "picked2d": {
                                "10": true,
                                "9": false
                            }
                        }
                    }
                ],
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "json": "{nodeCacheFolder}/output.json",
                "output": "{nodeCacheFolder}/output.usda"
            }
        },
        "Meshing_1": {
            "nodeType": "Meshing",
            "version": "7.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "6faa11968ef2f6de03ec08489505e2f6eecf284f",
            "inputs": {
                "input": "",
                "depthMapsFolder": "",
                "outputMeshFileType": "obj",
                "useBoundingBox": false,
                "boundingBox": {
                    "bboxTranslation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxRotation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxScale": {
                        "x": 1.0,
                        "y": 1.0,
                        "z": 1.0
                    }
                },
                "estimateSpaceFromSfM": true,
                "estimateSpaceMinObservations": 3,
                "estimateSpaceMinObservationAngle": 10.0,
                "maxInputPoints": 50000000,
                "maxPoints": 5000000,
                "maxPointsPerVoxel": 1000000,
                "minStep": 2,
                "partitioning": "singleBlock",
                "repartition": "multiResolution",
                "angleFactor": 15.0,
                "simFactor": 15.0,
                "minVis": 2,
                "pixSizeMarginInitCoef": 2.0,
                "pixSizeMarginFinalCoef": 4.0,
                "voteMarginFactor": 4.0,
                "contributeMarginFactor": 2.0,
                "simGaussianSizeInit": 10.0,
                "simGaussianSize": 10.0,
                "minAngleThreshold": 1.0,
                "refineFuse": true,
                "helperPointsGridSize": 10,
                "densify": false,
                "densifyNbFront": 1,
                "densifyNbBack": 1,
                "densifyScale": 20.0,
                "nPixelSizeBehind": 4.0,
                "fullWeight": 1.0,
                "voteFilteringForWeaklySupportedSurfaces": true,
                "addLandmarksToTheDensePointCloud": false,
                "invertTetrahedronBasedOnNeighborsNbIterations": 10,
                "minSolidAngleRatio": 0.2,
                "nbSolidAngleFilteringIterations": 2,
                "colorizeOutput": false,
                "addMaskHelperPoints": false,
                "maskHelperPointsWeight": 1.0,
                "maskBorderSize": 4,
                "maxNbConnectedHelperPoints": 50,
                "saveRawDensePointCloud": false,
                "exportDebugTetrahedralization": false,
                "seed": 0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}",
                "output": "{nodeCacheFolder}/densePointCloud.usda"
            }
        },
        "Meshing_2": {
            "nodeType": "Meshing",
            "version": "7.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3c8f6706b8c53ad2249919d54f7731d35006a585",
            "inputs": {
                "input": "rel/\u00e91.json",
                "depthMapsFolder": "",
                "outputMeshFileType": "stl",
                "useBoundingBox": true,
                "boundingBox": {
                    "bboxTranslation": {
                        "x": -1.5,
                        "y": 6.5,
                        "z": 0.30000000000000004
                    },
                    "bboxRotation": {
                        "x": 8.5,
                        "y": 123456.789,
                        "z": 10.5
                    },
                    "bboxScale": {
                        "x": 2.5e-07,
                        "y": 12.5,
                        "z": 1e-05
                    }
                },
                "estimateSpaceFromSfM": false,
                "estimateSpaceMinObservations": 85,
                "estimateSpaceMinObservationAngle": 16.5,
                "maxInputPoints": 99,
                "maxPoints": 106,
                "maxPointsPerVoxel": 113,
                "minStep": 120,
                "partitioning": "auto",
                "repartition": "multiResolution",
                "angleFactor": 2.5e-07,
                "simFactor": 24.5,
                "minVis": 155,
                "pixSizeMarginInitCoef": 26.5,
                "pixSizeMarginFinalCoef": 1e+16,
                "voteMarginFactor": 28.5,
                "contributeMarginFactor": -1.5,
                "simGaussianSizeInit": 30.5,
                "simGaussianSize": 0.30000000000000004,
                "minAngleThreshold": 32.5,
                "refineFuse": false,
                "helperPointsGridSize": 218,
                "densify": true,
                "densifyNbFront": 232,
                "densifyNbBack": 239,
                "densifyScale": 38.5,
                "nPixelSizeBehind": 1e+16,
                "fullWeight": 40.5,
                "voteFilteringForWeaklySupportedSurfaces": false,
                "addLandmarksToTheDensePointCloud": true,
                "invertTetrahedronBasedOnNeighborsNbIterations": 281,
                "minSolidAngleRatio": 44.5,
                "nbSolidAngleFilteringIterations": 295,
                "colorizeOutput": true,
                "addMaskHelperPoints": true,
                "maskHelperPointsWeight": 48.5,
                "maskBorderSize": 323,
                "maxNbConnectedHelperPoints": 330,
                "saveRawDensePointCloud": true,
                "exportDebugTetrahedralization": true,
                "seed": 351,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}",
                "output": "{nodeCacheFolder}/densePointCloud.usda"
            }
        },
        "Meshing_3": {
            "nodeType": "Meshing",
            "version": "7.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "64b1e666ae6da8904e93aa9074aecee4475b74a0",
            "inputs": {
                "input": "{MeshRemoveUnseenFaces_2.input}",
                "depthMapsFolder": "{MeshRemoveUnseenFaces_2.inputMesh}",
                "outputMeshFileType": "{MeshRemoveUnseenFaces_2.outputMeshFileType}",
                "useBoundingBox": "{MeshResampling_2.flipNormals}",
                "boundingBox": {
                    "bboxTranslation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxRotation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxScale": {
                        "x": 1.0,
                        "y": 1.0,
                        "z": 1.0
                    }
                },
                "estimateSpaceFromSfM": true,
                "estimateSpaceMinObservations": "{MeshRemoveUnseenFaces_2.minObservations}",
                "estimateSpaceMinObservationAngle": "{MeshResampling_2.simplificationFactor}",
                "maxInputPoints": "{MeshRemoveUnseenFaces_2.minVertices}",
                "maxPoints": "{MeshResampling_2.nbVertices}",
                "maxPointsPerVoxel": "{MeshResampling_2.minVertices}",
                "minStep": "{MeshResampling_2.maxVertices}",
                "partitioning": "{MeshRemoveUnseenFaces_2.verboseLevel}",
                "repartition": "{MeshResampling_2.verboseLevel}",
                "angleFactor": 15.0,
                "simFactor": 15.0,
                "minVis": "{MeshResampling_2.nbLloydIter}",
                "pixSizeMarginInitCoef": 2.0,
                "pixSizeMarginFinalCoef": 4.0,
                "voteMarginFactor": 4.0,
                "contributeMarginFactor": 2.0,
                "simGaussianSizeInit": 10.0,
                "simGaussianSize": 10.0,
                "minAngleThreshold": 1.0,
                "refineFuse": true,
                "helperPointsGridSize": 10,
                "densify": false,
                "densifyNbFront": 1,
                "densifyNbBack": 1,
                "densifyScale": 20.0,
                "nPixelSizeBehind": 4.0,
                "fullWeight": 1.0,
                "voteFilteringForWeaklySupportedSurfaces": true,
                "addLandmarksToTheDensePointCloud": false,
                "invertTetrahedronBasedOnNeighborsNbIterations": 10,
                "minSolidAngleRatio": 0.2,
                "nbSolidAngleFilteringIterations": 2,
                "colorizeOutput": false,
                "addMaskHelperPoints": false,
                "maskHelperPointsWeight": 1.0,
                "maskBorderSize": 4,
                "maxNbConnectedHelperPoints": 50,
                "saveRawDensePointCloud": false,
                "exportDebugTetrahedralization": false,
                "seed": 0,
                "verboseLevel": "{MeshResection_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}",
                "output": "{nodeCacheFolder}/densePointCloud.usda"
            }
        },
        "NodalSfM_1": {
            "nodeType": "NodalSfM",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "98f89398f455df1cd0e59b30b8be1fb2ff046584",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "pairs": "",
                "maxReprojectionError": 4.0,
                "minInliers": 35,
                "maxRansacIterations": 1024,
                "outlierThreshold": 2.0,
                "minObservations": 2,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "NodalSfM_2": {
            "nodeType": "NodalSfM",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a459508bc9213d33f040ab4843bb679b4fe4a743",
            "inputs": {
                "input": "rel/\u00e91.json",
                "tracksFilename": "",
                "pairs": "/data/x3",
                "maxReprojectionError": 4.5,
                "minInliers": 15,
                "maxRansacIterations": 22,
                "outlierThreshold": 0.30000000000000004,
                "minObservations": 36,
                "randomSeed": 43,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "NodalSfM_3": {
            "nodeType": "NodalSfM",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "d0e9396b5b0e45b9bf40ef8a8a9cfc6abd2909a9",
            "inputs": {
                "input": "{MeshResampling_2.input}",
                "tracksFilename": "{MeshResampling_2.output}",
                "pairs": "{MeshResection_2.input}",
                "maxReprojectionError": "{MeshResampling_2.simplificationFactor}",
                "minInliers": "{MeshResampling_2.nbVertices}",
                "maxRansacIterations": "{MeshResampling_2.minVertices}",
                "outlierThreshold": "{Meshing_2.angleFactor}",
                "minObservations": "{MeshResampling_2.maxVertices}",
                "randomSeed": "{MeshResampling_2.nbLloydIter}",
                "verboseLevel": "{MeshResampling_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "NormalIntegration_1": {
            "nodeType": "NormalIntegration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5a9d545ca841e387a0a17534777a574e55c0f322",
            "inputs": {
                "inputPath": "",
                "sfmDataFile": "",
                "downscale": 1,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "depthMap": "{nodeCacheFolder}/<POSE_ID>_depthMap.exr"
            }
        },
        "NormalIntegration_2": {
            "nodeType": "NormalIntegration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "32df6c8205dfea13c1c0be4820f47290785338b6",
            "inputs": {
                "inputPath": "rel/\u00e91.json",
                "sfmDataFile": "",
                "downscale": 1,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "depthMap": "{nodeCacheFolder}/<POSE_ID>_depthMap.exr"
            }
        },
        "NormalIntegration_3": {
            "nodeType": "NormalIntegration",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9229bc5ad38f7bffbd82ffa0eb5d7fdaa19d7dfe",
            "inputs": {
                "inputPath": "{MeshResection_2.input}",
                "sfmDataFile": "{MeshResection_2.mesh}",
                "downscale": "{Meshing_2.maxInputPoints}",
                "verboseLevel": "{MeshResection_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "depthMap": "{nodeCacheFolder}/<POSE_ID>_depthMap.exr"
            }
        },
        "NormalMapRendering_1": {
            "nodeType": "NormalMapRendering",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "fc5bdb6bebc33b4ab686c1c7f81e556b309f5df1",
            "inputs": {
                "input": "",
                "mesh": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "normal": "{nodeCacheFolder}/<VIEW_ID>_normalMap.exr"
            }
        },
        "NormalMapRendering_2": {
            "nodeType": "NormalMapRendering",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "f3100d38740307aab3dbce4a3a75aad992eb10bc",
            "inputs": {
                "input": "rel/\u00e91.json",
                "mesh": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "normal": "{nodeCacheFolder}/<VIEW_ID>_normalMap.exr"
            }
        },
        "NormalMapRendering_3": {
            "nodeType": "NormalMapRendering",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1563f4c3aea61f866dd50bec5cf98a09f4881384",
            "inputs": {
                "input": "{Meshing_2.input}",
                "mesh": "{Meshing_2.depthMapsFolder}",
                "verboseLevel": "{Meshing_2.outputMeshFileType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "normal": "{nodeCacheFolder}/<VIEW_ID>_normalMap.exr"
            }
        },
        "PanoramaCompositing_1": {
            "nodeType": "PanoramaCompositing",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "2857d7b4585de69787d961ebd86ba5978e7b1c32",
            "inputs": {
                "input": "",
                "warpingFolder": "",
                "labels": "",
                "compositerType": "multiband",
                "forceMinPyramidLevels": 0,
                "maxThreads": 4,
                "useTiling": true,
                "storageDataType": "float",
                "overlayType": "none",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "PanoramaCompositing_2": {
            "nodeType": "PanoramaCompositing",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "20b430033aa5334baefbefd90e5a8c7db551361c",
            "inputs": {
                "input": "rel/\u00e91.json",
                "warpingFolder": "",
                "labels": "/data/x3",
                "compositerType": "alpha",
                "forceMinPyramidLevels": 15,
                "maxThreads": 22,
                "useTiling": false,
                "storageDataType": "float",
                "overlayType": "borders",
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "PanoramaCompositing_3": {
            "nodeType": "PanoramaCompositing",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "de86c93f6e626a987f8401a298f9e9645d185278",
            "inputs": {
                "input": "{NodalSfM_2.input}",
                "warpingFolder": "{NodalSfM_2.tracksFilename}",
                "labels": "{NodalSfM_2.pairs}",
                "compositerType": "{NodalSfM_2.verboseLevel}",
                "forceMinPyramidLevels": "{NodalSfM_2.minInliers}",
                "maxThreads": "{NodalSfM_2.maxRansacIterations}",
                "useTiling": true,
                "storageDataType": "{NormalIntegration_2.verboseLevel}",
                "overlayType": "{NormalMapRendering_2.verboseLevel}",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "PanoramaEstimation_1": {
            "nodeType": "PanoramaEstimation",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9f87b4a8742e3787412b6f665ca92983f7e6e99e",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "matchesFolders": [],
                "describerTypes": [
                    "sift"
                ],
                "offsetLongitude": 0.0,
                "offsetLatitude": 0.0,
                "rotationAveraging": "L2_minimization",
                "relativeRotation": "rotation_matrix",
                "rotationAveragingWeighting": true,
                "filterMatches": false,
                "refine": true,
                "lockAllIntrinsics": false,
                "maxAngleToPrior": 20.0,
                "maxAngleToPriorRefined": 2.0,
                "maxAngularError": 100.0,
                "intermediateRefineWithFocal": false,
                "intermediateRefineWithFocalDist": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaEstimation_2": {
            "nodeType": "PanoramaEstimation",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "63b6600b6a1259bf2b30dc321c9414ebfad7803d",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "matchesFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "describerTypes": [],
                "offsetLongitude": 0.30000000000000004,
                "offsetLatitude": 8.5,
                "rotationAveraging": "L2_minimization",
                "relativeRotation": "homography_matrix",
                "rotationAveragingWeighting": false,
                "filterMatches": true,
                "refine": false,
                "lockAllIntrinsics": true,
                "maxAngleToPrior": 1e+16,
                "maxAngleToPriorRefined": 16.5,
                "maxAngularError": -1.5,
                "intermediateRefineWithFocal": true,
                "intermediateRefineWithFocalDist": true,
                "randomSeed": 120,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaEstimation_3": {
            "nodeType": "PanoramaEstimation",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "28b69e1ceab1fd32feab1192c83a386108f29433",
            "inputs": {
                "input": "{NormalIntegration_2.inputPath}",
                "featuresFolders": [
                    "{PanoramaCompositing_2.output}"
                ],
                "matchesFolders": [
                    "{PanoramaCompositing_2.output}"
                ],
                "describerTypes": [
                    "sift"
                ],
                "offsetLongitude": 0.0,
                "offsetLatitude": 0.0,
                "rotationAveraging": "{NormalIntegration_2.verboseLevel}",
                "relativeRotation": "{NormalMapRendering_2.verboseLevel}",
                "rotationAveragingWeighting": "{PanoramaCompositing_2.useTiling}",
                "filterMatches": false,
                "refine": true,
                "lockAllIntrinsics": false,
                "maxAngleToPrior": 20.0,
                "maxAngleToPriorRefined": 2.0,
                "maxAngularError": 100.0,
                "intermediateRefineWithFocal": false,
                "intermediateRefineWithFocalDist": false,
                "randomSeed": "{NormalIntegration_2.downscale}",
                "verboseLevel": "{PanoramaCompositing_2.compositerType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaInit_1": {
            "nodeType": "PanoramaInit",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3c70e4eb5b817711938f417b58f713df5a6958e0",
            "inputs": {
                "input": "",
                "initializeCameras": "No",
                "config": "",
                "yawCW": true,
                "buildContactSheet": true,
                "nbViewsPerLine": [],
                "useFisheye": false,
                "estimateFisheyeCircle": true,
                "fisheyeCenterOffset": {
                    "fisheyeCenterOffset_x": 0.0,
                    "fisheyeCenterOffset_y": 0.0
                },
                "fisheyeRadius": 96.0,
                "inputAngle": "None",
                "debugFisheyeCircleEstimation": false,
                "randomSeed": 1,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "contactSheet": "{nodeCacheFolder}/contactSheetImage.jpg",
                "outSfMData": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "PanoramaInit_2": {
            "nodeType": "PanoramaInit",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "2c77b59b034f5c3946a4945f8e4d68cffd21f619",
            "inputs": {
                "input": "rel/\u00e91.json",
                "initializeCameras": "Horizontal",
                "config": "/data/x3",
                "yawCW": false,
                "buildContactSheet": false,
                "nbViewsPerLine": [
                    22,
                    29
                ],
                "useFisheye": true,
                "estimateFisheyeCircle": false,
                "fisheyeCenterOffset": {
                    "fisheyeCenterOffset_x": 10.5,
                    "fisheyeCenterOffset_y": 2.5e-07
                },
                "fisheyeRadius": 12.5,
                "inputAngle": "rotate90",
                "debugFisheyeCircleEstimation": true,
                "randomSeed": 85,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "contactSheet": "{nodeCacheFolder}/contactSheetImage.jpg",
                "outSfMData": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "PanoramaInit_3": {
            "nodeType": "PanoramaInit",
            "version": "2.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "56b15507c996b2a6333bb15eda49cf5d37c639ef",
            "inputs": {
                "input": "{NormalMapRendering_2.input}",
                "initializeCameras": "{NormalMapRendering_2.verboseLevel}",
                "config": "{NormalMapRendering_2.mesh}",
                "yawCW": "{PanoramaCompositing_2.useTiling}",
                "buildContactSheet": "{PanoramaEstimation_2.rotationAveragingWeighting}",
                "nbViewsPerLine": [
                    "{PanoramaEstimation_2.randomSeed}"
                ],
                "useFisheye": "{PanoramaEstimation_2.filterMatches}",
                "estimateFisheyeCircle": "{PanoramaEstimation_2.refine}",
                "fisheyeCenterOffset": {
                    "fisheyeCenterOffset_x": 0.0,
                    "fisheyeCenterOffset_y": 0.0
                },
                "fisheyeRadius": "{PanoramaEstimation_2.offsetLongitude}",
                "inputAngle": "{PanoramaCompositing_2.compositerType}",
                "debugFisheyeCircleEstimation": "{PanoramaEstimation_2.lockAllIntrinsics}",
                "randomSeed": "{PanoramaCompositing_2.maxThreads}",
                "verboseLevel": "{PanoramaCompositing_2.storageDataType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "contactSheet": "{nodeCacheFolder}/contactSheetImage.jpg",
                "outSfMData": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "PanoramaMerging_1": {
            "nodeType": "PanoramaMerging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e1a1422e8660c122fd97329ce638dd1c86917f85",
            "inputs": {
                "input": "",
                "compositingFolder": "",
                "outputFileType": "exr",
                "useTiling": true,
                "storageDataType": "float",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPanorama": "{nodeCacheFolder}/panorama.{outputFileTypeValue}"
            }
        },
        "PanoramaMerging_2": {
            "nodeType": "PanoramaMerging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4b5b38da61a2bc239f84e7824f64a7733c7a5ef5",
            "inputs": {
                "input": "rel/\u00e91.json",
                "compositingFolder": "",
                "outputFileType": "exr",
                "useTiling": false,
                "storageDataType": "half",
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPanorama": "{nodeCacheFolder}/panorama.{outputFileTypeValue}"
            }
        },
        "PanoramaMerging_3": {
            "nodeType": "PanoramaMerging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "15cf8bda9a2ddae7f8696269c6e3586701702862",
            "inputs": {
                "input": "{PanoramaCompositing_2.input}",
                "compositingFolder": "{PanoramaCompositing_2.warpingFolder}",
                "outputFileType": "{PanoramaCompositing_2.compositerType}",
                "useTiling": "{PanoramaCompositing_2.useTiling}",
                "storageDataType": "{PanoramaCompositing_2.storageDataType}",
                "verboseLevel": "{PanoramaCompositing_2.overlayType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPanorama": "{nodeCacheFolder}/panorama.{outputFileTypeValue}"
            }
        },
        "PanoramaPostProcessing_1": {
            "nodeType": "PanoramaPostProcessing",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "0d57245353840fd29b4bf807f7e2f5246d23d473",
            "inputs": {
                "inputPanorama": "",
                "fillHoles": false,
                "exportLevels": false,
                "lastLevelMaxSize": 3840,
                "previewSize": 1000,
                "outputColorSpace": "Linear",
                "compressionMethod": "auto",
                "compressionLevel": 0,
                "panoramaName": "panorama.exr",
                "previewName": "panoramaPreview.jpg",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPanoramaPreview": "{nodeCacheFolder}/panoramaPreview.jpg",
                "outputPanorama": "{nodeCacheFolder}/panorama.exr",
                "downscaledPanoramaLevels": "{nodeCacheFolder}/panorama_level_*.exr"
            }
        },
        "PanoramaPostProcessing_2": {
            "nodeType": "PanoramaPostProcessing",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "f937487bb0eaba85a3ee91f0858e3ad94486e631",
            "inputs": {
                "inputPanorama": "rel/\u00e91.json",
                "fillHoles": true,
                "exportLevels": true,
                "lastLevelMaxSize": 8,
                "previewSize": 15,
                "outputColorSpace": "Linear ARRI Wide Gamut 3",
                "compressionMethod": "b44",
                "compressionLevel": 36,
                "panoramaName": "it's \"9\"",
                "previewName": "\u00e9\n10",
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPanoramaPreview": "{nodeCacheFolder}/\u00e9\n10",
                "outputPanorama": "{nodeCacheFolder}/it's \"9\"",
                "downscaledPanoramaLevels": "{nodeCacheFolder}/it's \"9\"_level_*.exr"
            }
        },
        "PanoramaPostProcessing_3": {
            "nodeType": "PanoramaPostProcessing",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a5eee6a1e44e280fc1a878341e29bd2d604889c4",
            "inputs": {
                "inputPanorama": "{PanoramaEstimation_2.input}",
                "fillHoles": "{PanoramaEstimation_2.rotationAveragingWeighting}",
                "exportLevels": "{PanoramaEstimation_2.filterMatches}",
                "lastLevelMaxSize": "{PanoramaEstimation_2.randomSeed}",
                "previewSize": "{PanoramaInit_2.randomSeed}",
                "outputColorSpace": "{PanoramaEstimation_2.rotationAveraging}",
                "compressionMethod": "{PanoramaEstimation_2.relativeRotation}",
                "compressionLevel": 0,
                "panoramaName": "panorama.exr",
                "previewName": "panoramaPreview.jpg",
                "verboseLevel": "{PanoramaEstimation_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPanoramaPreview": "{nodeCacheFolder}/panoramaPreview.jpg",
                "outputPanorama": "{nodeCacheFolder}/panorama.exr",
                "downscaledPanoramaLevels": "{nodeCacheFolder}/panorama_level_*.exr"
            }
        },
        "PanoramaPrepareImages_1": {
            "nodeType": "PanoramaPrepareImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "640db0d1086d508503f5f14fa343b11b5b8b6bbd",
            "inputs": {
                "input": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/"
            }
        },
        "PanoramaPrepareImages_2": {
            "nodeType": "PanoramaPrepareImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "62205b817dc49e346ccb94c817e546e4bb64e7f1",
            "inputs": {
                "input": "rel/\u00e91.json",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/\u00e91.json"
            }
        },
        "PanoramaPrepareImages_3": {
            "nodeType": "PanoramaPrepareImages",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "426df4ecfb7f20bf7cb8368d3261eeeea03de151",
            "inputs": {
                "input": "{PanoramaInit_2.input}",
                "verboseLevel": "{PanoramaInit_2.initializeCameras}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/\u00e91.json"
            }
        },
        "PanoramaRefining_1": {
            "nodeType": "PanoramaRefining",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a6f6f97129865c02d1da1a46edafabe10970d7fc",
            "inputs": {
                "input": "",
                "pairs": "",
                "tracksFilename": "",
                "intermediateRefineWithFocal": false,
                "intermediateRefineWithFocalDist": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaRefining_2": {
            "nodeType": "PanoramaRefining",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "548612cb70eff43f78dc0397df7944ca252621de",
            "inputs": {
                "input": "rel/\u00e91.json",
                "pairs": "",
                "tracksFilename": "/data/x3",
                "intermediateRefineWithFocal": true,
                "intermediateRefineWithFocalDist": true,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaRefining_3": {
            "nodeType": "PanoramaRefining",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e79c3796b268c639e982a5972f54431ede68da51",
            "inputs": {
                "input": "{PanoramaMerging_2.input}",
                "pairs": "{PanoramaMerging_2.compositingFolder}",
                "tracksFilename": "{PanoramaMerging_2.outputPanorama}",
                "intermediateRefineWithFocal": "{PanoramaMerging_2.useTiling}",
                "intermediateRefineWithFocalDist": "{PanoramaPostProcessing_2.fillHoles}",
                "verboseLevel": "{PanoramaMerging_2.outputFileType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaRigging_1": {
            "nodeType": "PanoramaRigging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a97d6ffe5f8b09c83fc1ea0bf717ca52ddafdace",
            "inputs": {
                "input": "",
                "rigDescription": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaRigging_2": {
            "nodeType": "PanoramaRigging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "bc99735e0e4928f441523d4ffee815cf21f1dcd1",
            "inputs": {
                "input": "rel/\u00e91.json",
                "rigDescription": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaRigging_3": {
            "nodeType": "PanoramaRigging",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "34e29571ba6fa095ccec7b6ecac3fa75d8ee1a75",
            "inputs": {
                "input": "{PanoramaPostProcessing_2.inputPanorama}",
                "rigDescription": "{PanoramaPostProcessing_2.outputPanoramaPreview}",
                "verboseLevel": "{PanoramaPostProcessing_2.outputColorSpace}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/panorama.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "PanoramaSeams_1": {
            "nodeType": "PanoramaSeams",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "fd31e496be0bb3efd66072ed1b71219908a0cc78",
            "inputs": {
                "input": "",
                "warpingFolder": "",
                "maxWidth": 5000,
                "useGraphCut": true,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/labels.exr",
                "outputSfm": "{nodeCacheFolder}/panorama.sfm"
            }
        },
        "PanoramaSeams_2": {
            "nodeType": "PanoramaSeams",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ab64fe5e1d1f292c879e3b26eff3c19d1792452c",
            "inputs": {
                "input": "rel/\u00e91.json",
                "warpingFolder": "",
                "maxWidth": 1,
                "useGraphCut": false,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/labels.exr",
                "outputSfm": "{nodeCacheFolder}/panorama.sfm"
            }
        },
        "PanoramaSeams_3": {
            "nodeType": "PanoramaSeams",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a2380287937105b8c0ffe7b205e6da781cd627e8",
            "inputs": {
                "input": "{PanoramaPrepareImages_2.input}",
                "warpingFolder": "{PanoramaPrepareImages_2.output}",
                "maxWidth": 5000,
                "useGraphCut": "{PanoramaRefining_2.intermediateRefineWithFocal}",
                "verboseLevel": "{PanoramaPrepareImages_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/labels.exr",
                "outputSfm": "{nodeCacheFolder}/panorama.sfm"
            }
        },
        "PanoramaWarping_1": {
            "nodeType": "PanoramaWarping",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "a7ffff678019ec1722c54744831b26725eb4933f",
            "inputs": {
                "input": "",
                "estimateResolution": true,
                "panoramaWidth": 10000,
                "percentUpscale": 50,
                "maxPanoramaWidth": 70000,
                "workingColorSpace": "Linear",
                "storageDataType": "float",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "PanoramaWarping_2": {
            "nodeType": "PanoramaWarping",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "9afa7ab04ddcbb0b89de545ff6f288ccd2684680",
            "inputs": {
                "input": "rel/\u00e91.json",
                "estimateResolution": false,
                "panoramaWidth": 1,
                "percentUpscale": 8,
                "maxPanoramaWidth": 15,
                "workingColorSpace": "Linear ARRI Wide Gamut 3",
                "storageDataType": "auto",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "PanoramaWarping_3": {
            "nodeType": "PanoramaWarping",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 5,
                "size": 0,
                "split": 0
            },
            "uid": "44a5273cdaaa3da1acf289119f2d0371597bccc1",
            "inputs": {
                "input": "{PanoramaRefining_2.input}",
                "estimateResolution": "{PanoramaRefining_2.intermediateRefineWithFocal}",
                "panoramaWidth": "{PanoramaSeams_2.maxWidth}",
                "percentUpscale": 50,
                "maxPanoramaWidth": 70000,
                "workingColorSpace": "{PanoramaRefining_2.verboseLevel}",
                "storageDataType": "{PanoramaRigging_2.verboseLevel}",
                "verboseLevel": "{PanoramaSeams_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "PhotometricStereo_1": {
            "nodeType": "PhotometricStereo",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "2fc3e625fa7316b872f11d776f396934c011483d",
            "inputs": {
                "inputPath": "",
                "pathToJSONLightFile": "defaultJSON.txt",
                "maskPath": "",
                "SHOrder": "0",
                "removeAmbient": false,
                "isRobust": false,
                "downscale": 1,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPath": "{nodeCacheFolder}",
                "outputSfmDataAlbedo": "{nodeCacheFolder}/albedoMaps.sfm",
                "outputSfmDataNormal": "{nodeCacheFolder}/normalMaps.sfm",
                "outputSfmDataNormalPNG": "{nodeCacheFolder}/normalMapsPNG.sfm",
                "normals": "{nodeCacheFolder}/<POSE_ID>_normals.exr",
                "normalsPNG": "{nodeCacheFolder}/<POSE_ID>_normals.png",
                "normalsWorld": "{nodeCacheFolder}/<POSE_ID>_normals_w.exr",
                "albedo": "{nodeCacheFolder}/<POSE_ID>_albedo.png"
            }
        },
        "PhotometricStereo_2": {
            "nodeType": "PhotometricStereo",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "476137977989ae133909d4b68d4b5fea58d89a3b",
            "inputs": {
                "inputPath": "rel/\u00e91.json",
                "pathToJSONLightFile": "",
                "maskPath": "/data/x3",
                "SHOrder": "1",
                "removeAmbient": true,
                "isRobust": true,
                "downscale": 29,
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPath": "{nodeCacheFolder}",
                "outputSfmDataAlbedo": "{nodeCacheFolder}/albedoMaps.sfm",
                "outputSfmDataNormal": "{nodeCacheFolder}/normalMaps.sfm",
                "outputSfmDataNormalPNG": "{nodeCacheFolder}/normalMapsPNG.sfm",
                "normals": "{nodeCacheFolder}/<POSE_ID>_normals.exr",
                "normalsPNG": "{nodeCacheFolder}/<POSE_ID>_normals.png",
                "normalsWorld": "{nodeCacheFolder}/<POSE_ID>_normals_w.exr",
                "albedo": "{nodeCacheFolder}/<POSE_ID>_albedo.png"
            }
        },
        "PhotometricStereo_3": {
            "nodeType": "PhotometricStereo",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c086b79e9f68c372aa6629d6476bd72ef93a6a99",
            "inputs": {
                "inputPath": "{PanoramaRigging_2.input}",
                "pathToJSONLightFile": "{PanoramaRigging_2.rigDescription}",
                "maskPath": "{PanoramaRigging_2.output}",
                "SHOrder": "{PanoramaRigging_2.verboseLevel}",
                "removeAmbient": "{PanoramaSeams_2.useGraphCut}",
                "isRobust": "{PanoramaWarping_2.estimateResolution}",
                "downscale": "{PanoramaSeams_2.maxWidth}",
                "verboseLevel": "{PanoramaSeams_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputPath": "{nodeCacheFolder}",
                "outputSfmDataAlbedo": "{nodeCacheFolder}/albedoMaps.sfm",
                "outputSfmDataNormal": "{nodeCacheFolder}/normalMaps.sfm",
                "outputSfmDataNormalPNG": "{nodeCacheFolder}/normalMapsPNG.sfm",
                "normals": "{nodeCacheFolder}/<POSE_ID>_normals.exr",
                "normalsPNG": "{nodeCacheFolder}/<POSE_ID>_normals.png",
                "normalsWorld": "{nodeCacheFolder}/<POSE_ID>_normals_w.exr",
                "albedo": "{nodeCacheFolder}/<POSE_ID>_albedo.png"
            }
        },
        "PrepareDenseScene_1": {
            "nodeType": "PrepareDenseScene",
            "version": "3.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "f0b4fb5552a51de831900e94d8901278c5bca7e4",
            "inputs": {
                "input": "",
                "imagesFolders": [],
                "masksFolders": [],
                "maskExtension": "png",
                "outputFileType": "exr",
                "saveMetadata": true,
                "saveMatricesTxtFiles": false,
                "evCorrection": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "undistorted": "{nodeCacheFolder}/<VIEW_ID>.{outputFileTypeValue}"
            }
        },
        "PrepareDenseScene_2": {
            "nodeType": "PrepareDenseScene",
            "version": "3.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "0101a11eb4b23a8e07e41707782340d3339eff84",
            "inputs": {
                "input": "rel/\u00e91.json",
                "imagesFolders": [
                    "",
                    "/data/x3"
                ],
                "masksFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "maskExtension": "exr",
                "outputFileType": "exr",
                "saveMetadata": false,
                "saveMatricesTxtFiles": true,
                "evCorrection": true,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "undistorted": "{nodeCacheFolder}/<VIEW_ID>.{outputFileTypeValue}"
            }
        },
        "PrepareDenseScene_3": {
            "nodeType": "PrepareDenseScene",
            "version": "3.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "dd3e5aa8534838c08283efdc00f0219d0836b28c",
            "inputs": {
                "input": "{PanoramaSeams_2.input}",
                "imagesFolders": [
                    "{PhotometricStereo_2.albedo}"
                ],
                "masksFolders": [
                    "{PhotometricStereo_2.albedo}"
                ],
                "maskExtension": "{PanoramaSeams_2.verboseLevel}",
                "outputFileType": "{PanoramaWarping_2.workingColorSpace}",
                "saveMetadata": "{PanoramaSeams_2.useGraphCut}",
                "saveMatricesTxtFiles": "{PanoramaWarping_2.estimateResolution}",
                "evCorrection": "{PhotometricStereo_2.removeAmbient}",
                "verboseLevel": "{PanoramaWarping_2.storageDataType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "undistorted": "{nodeCacheFolder}/<VIEW_ID>.{outputFileTypeValue}"
            }
        },
        "RelativePoseEstimating_1": {
            "nodeType": "RelativePoseEstimating",
            "version": "3.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 25,
                "size": 0,
                "split": 0
            },
            "uid": "73a5bd794d06833eeab03d9bf27068275db9b88c",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "enforcePureRotation": false,
                "countIterations": 1024,
                "minInliers": 35,
                "distanceThreshold": 4.0,
                "imagePairsList": "",
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "RelativePoseEstimating_2": {
            "nodeType": "RelativePoseEstimating",
            "version": "3.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 25,
                "size": 0,
                "split": 0
            },
            "uid": "c3527bd3a65571c99f5c361e597c5b6a2ad4695a",
            "inputs": {
                "input": "rel/\u00e91.json",
                "tracksFilename": "",
                "enforcePureRotation": true,
                "countIterations": 8,
                "minInliers": 15,
                "distanceThreshold": 6.5,
                "imagePairsList": "/data/x7",
                "randomSeed": 36,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "RelativePoseEstimating_3": {
            "nodeType": "RelativePoseEstimating",
            "version": "3.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 25,
                "size": 0,
                "split": 0
            },
            "uid": "af0c8b4bf2979b3fe04763418b5ae98e0306897f",
            "inputs": {
                "input": "{PanoramaWarping_2.input}",
                "tracksFilename": "{PanoramaWarping_2.output}",
                "enforcePureRotation": "{PanoramaWarping_2.estimateResolution}",
                "countIterations": "{PanoramaWarping_2.panoramaWidth}",
                "minInliers": "{PhotometricStereo_2.downscale}",
                "distanceThreshold": 4.0,
                "imagePairsList": "{PhotometricStereo_2.inputPath}",
                "randomSeed": 5489,
                "verboseLevel": "{PanoramaWarping_2.workingColorSpace}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "SampleScene_1": {
            "nodeType": "SampleScene",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "daf680cfd49c2b30661b7965025865b2c6952c9a",
            "inputs": {
                "scene": "sphere",
                "randomSeed": 1
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sampleScene.sfm"
            }
        },
        "SampleScene_2": {
            "nodeType": "SampleScene",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "bfa4909ca047b44461cd38cee17702d5d13bd040",
            "inputs": {
                "scene": "sphere",
                "randomSeed": -6
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sampleScene.sfm"
            }
        },
        "SampleScene_3": {
            "nodeType": "SampleScene",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1181c768e956a0249a0d730a666ebe7089ac0b49",
            "inputs": {
                "scene": "{PhotometricStereo_2.SHOrder}",
                "randomSeed": "{PhotometricStereo_2.downscale}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sampleScene.sfm"
            }
        },
        "SelectConnectedViews_1": {
            "nodeType": "SelectConnectedViews",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "36bb6dded9fb67b0343fa2425e9618582300158d",
            "inputs": {
                "input": "",
                "maxTCams": 10,
                "minViewAngle": 2.0,
                "maxViewAngle": 70.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/connectedViews.txt"
            }
        },
        "SelectConnectedViews_2": {
            "nodeType": "SelectConnectedViews",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "bad3d5ae15fa7de92dbf701fa215619671a272cb",
            "inputs": {
                "input": "rel/\u00e91.json",
                "maxTCams": -6,
                "minViewAngle": 1e+16,
                "maxViewAngle": 4.5,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/connectedViews.txt"
            }
        },
        "SelectConnectedViews_3": {
            "nodeType": "SelectConnectedViews",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "99f8e4b12417ba0192b2aeb0ec43d42948faf610",
            "inputs": {
                "input": "{PrepareDenseScene_2.input}",
                "maxTCams": "{RelativePoseEstimating_2.countIterations}",
                "minViewAngle": "{RelativePoseEstimating_2.distanceThreshold}",
                "maxViewAngle": 70.0,
                "verboseLevel": "{PrepareDenseScene_2.maskExtension}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/connectedViews.txt"
            }
        },
        "SfMAlignment_1": {
            "nodeType": "SfMAlignment",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5003c191ca9bd5eecd5b10dcb7ccfaf2d1f091ab",
            "inputs": {
                "input": "",
                "reference": "",
                "method": "from_cameras_viewid",
                "fileMatchingPattern": ".*\\/(.*?)\\.\\w{3}",
                "metadataMatchingList": [],
                "applyScale": true,
                "applyRotation": true,
                "applyTranslation": true,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMAlignment_2": {
            "nodeType": "SfMAlignment",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "934d2e1c1dc564f61b3bf6396321efe7c7d1f6c3",
            "inputs": {
                "input": "rel/\u00e91.json",
                "reference": "",
                "method": "from_cameras_metadata",
                "fileMatchingPattern": "x y 4",
                "metadataMatchingList": [
                    "rel/\u00e95.json",
                    ""
                ],
                "applyScale": false,
                "applyRotation": false,
                "applyTranslation": false,
                "randomSeed": 50,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/\u00e91.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMAlignment_3": {
            "nodeType": "SfMAlignment",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a138fc2a930389e6fed58f92a81e94cd24e26978",
            "inputs": {
                "input": "{RelativePoseEstimating_2.input}",
                "reference": "{RelativePoseEstimating_2.tracksFilename}",
                "method": "{RelativePoseEstimating_2.verboseLevel}",
                "fileMatchingPattern": ".*\\/(.*?)\\.\\w{3}",
                "metadataMatchingList": [
                    "{SelectConnectedViews_2.output}"
                ],
                "applyScale": "{RelativePoseEstimating_2.enforcePureRotation}",
                "applyRotation": true,
                "applyTranslation": true,
                "randomSeed": "{RelativePoseEstimating_2.countIterations}",
                "verboseLevel": "{SampleScene_2.scene}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/\u00e91.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMBootStrapping_1": {
            "nodeType": "SfMBootStrapping",
            "version": "4.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "00d776061058a32f1d633bee6c88a7252d5c22fe",
            "inputs": {
                "input": "",
                "method": "classic",
                "tracksFilename": "",
                "meshFilename": "",
                "pairs": "",
                "minAngleSoftInitialPair": 5.0,
                "minAngleHardInitialPair": 1.0,
                "maxAngleInitialPair": 40.0,
                "initialPairA": "",
                "initialPairB": "",
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/bootstrap.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMBootStrapping_2": {
            "nodeType": "SfMBootStrapping",
            "version": "4.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a7da3246e7a2af3f0e0cbdc1042eab15b43fca9c",
            "inputs": {
                "input": "rel/\u00e91.json",
                "method": "mesh_single",
                "tracksFilename": "/data/x3",
                "meshFilename": "/data/a b/d4.sfm",
                "pairs": "rel/\u00e95.json",
                "minAngleSoftInitialPair": 6.5,
                "minAngleHardInitialPair": 0.30000000000000004,
                "maxAngleInitialPair": 8.5,
                "initialPairA": "rel/\u00e99.json",
                "initialPairB": "",
                "randomSeed": 57,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/bootstrap.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMBootStrapping_3": {
            "nodeType": "SfMBootStrapping",
            "version": "4.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "db4de3abb8ed8e47e9a05249e7541adbcbb88430",
            "inputs": {
                "input": "{SampleScene_2.output}",
                "method": "{SampleScene_2.scene}",
                "tracksFilename": "{SelectConnectedViews_2.input}",
                "meshFilename": "{SelectConnectedViews_2.output}",
                "pairs": "{SfMAlignment_2.input}",
                "minAngleSoftInitialPair": "{SelectConnectedViews_2.minViewAngle}",
                "minAngleHardInitialPair": "{SelectConnectedViews_2.maxViewAngle}",
                "maxAngleInitialPair": 40.0,
                "initialPairA": "{SfMAlignment_2.reference}",
                "initialPairB": "{SfMAlignment_2.output}",
                "randomSeed": "{SampleScene_2.randomSeed}",
                "verboseLevel": "{SelectConnectedViews_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/bootstrap.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMChecking_1": {
            "nodeType": "SfMChecking",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "6e9e39fd841dd4da0ce608910d4e29e0fc2d7ea3",
            "inputs": {
                "input": "",
                "poseCompletion": 80.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMChecking_2": {
            "nodeType": "SfMChecking",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "03f2045964813a308c9941a7417b213fdcdbab59",
            "inputs": {
                "input": "rel/\u00e91.json",
                "poseCompletion": 2.5,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMChecking_3": {
            "nodeType": "SfMChecking",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a3120089797c02a72a59a165dd8c9d5401773ef5",
            "inputs": {
                "input": "{SelectConnectedViews_2.input}",
                "poseCompletion": "{SelectConnectedViews_2.minViewAngle}",
                "verboseLevel": "{SelectConnectedViews_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMColorizing_1": {
            "nodeType": "SfMColorizing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ced5abd9fb55a0435a6a409508bb21ac555b32ef",
            "inputs": {
                "input": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMColorizing_2": {
            "nodeType": "SfMColorizing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "34f435e98c2e0322624f5722f70634f36ce86c44",
            "inputs": {
                "input": "rel/\u00e91.json",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMColorizing_3": {
            "nodeType": "SfMColorizing",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3d0b72164ca50de24745410e17b7302a14b10cf4",
            "inputs": {
                "input": "{SfMAlignment_2.input}",
                "verboseLevel": "{SfMAlignment_2.method}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMDataIntersection_1": {
            "nodeType": "SfMDataIntersection",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "72bd69df172bfa3942bc4e327fc6b51a99c8b833",
            "inputs": {
                "input": "",
                "inputA": "",
                "inputB": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMDataIntersection_2": {
            "nodeType": "SfMDataIntersection",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "20b55c6169f9438d2d4b2af79d571324054db2ce",
            "inputs": {
                "input": "rel/\u00e91.json",
                "inputA": "",
                "inputB": "/data/x3",
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMDataIntersection_3": {
            "nodeType": "SfMDataIntersection",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "239d31241605706ccfb428b1210e89019a4c75b4",
            "inputs": {
                "input": "{SfMBootStrapping_2.input}",
                "inputA": "{SfMBootStrapping_2.tracksFilename}",
                "inputB": "{SfMBootStrapping_2.meshFilename}",
                "verboseLevel": "{SfMBootStrapping_2.method}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMDistances_1": {
            "nodeType": "SfMDistances",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1c626acfbfc567bf76c6eb4a150f9d1d2738d5ad",
            "inputs": {
                "input": "",
                "objectType": "landmarks",
                "landmarksDescriberTypes": [
                    "cctag3"
                ],
                "A": "",
                "B": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "SfMDistances_2": {
            "nodeType": "SfMDistances",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "24f12d8e1486060d5d8316077cccda6f4cf9aefc",
            "inputs": {
                "input": "rel/\u00e91.json",
                "objectType": "landmarks",
                "landmarksDescriberTypes": [],
                "A": "x y 4",
                "B": "it's \"5\"",
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "SfMDistances_3": {
            "nodeType": "SfMDistances",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5052ec0b56ad9b36892bdf1a48c4db1bdcf8c6d0",
            "inputs": {
                "input": "{SfMChecking_2.input}",
                "objectType": "{SfMChecking_2.verboseLevel}",
                "landmarksDescriberTypes": [
                    "cctag3"
                ],
                "A": "",
                "B": "",
                "verboseLevel": "{SfMColorizing_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "SfMExpanding_1": {
            "nodeType": "SfMExpanding",
            "version": "2.8",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9bba15f77a249adeb7473dfa9f0ee55ef0123ba7",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "meshFilename": "",
                "localizerEstimatorMaxIterations": 50000,
                "localizerEstimatorError": 0.0,
                "enableDepthPrior": true,
                "ignoreMultiviewOnPrior": false,
                "lockScenePreviouslyReconstructed": false,
                "useLocalBA": true,
                "useTemporalConstraint": false,
                "tscPositionWeight": 10.0,
                "tscOrientationWeight": 10.0,
                "tscC0positionWeight": 0.0,
                "tscC1positionWeight": 1.0,
                "tscC2positionWeight": 1.0,
                "tscC0orientationWeight": 0.0,
                "tscC1orientationWeight": 1.0,
                "tscC2orientationWeight": 1.0,
                "tscLand2ViewsRegWeight": 0.0,
                "tscTrajLengthRegWeight": 0.0,
                "localBAGraphDistance": 1,
                "nbFirstUnstableCameras": 30,
                "maxImagesPerGroup": 30,
                "bundleAdjustmentMaxOutliers": 50,
                "weakResectionSize": 100,
                "minNumberOfObservationsForTriangulation": 2,
                "minAngleForTriangulation": 3.0,
                "minAngleForLandmark": 2.0,
                "maxReprojectionError": 4.0,
                "maxTriangulationError": 8.0,
                "maxIterationCount": 50,
                "lockAllIntrinsics": false,
                "enableStructureRefinement": true,
                "enableObservationsWeighting": false,
                "lossParameter": 16.0,
                "minNbCamerasToRefinePrincipalPoint": 3,
                "useRigConstraint": true,
                "rigMinNbCamerasForCalibration": 20,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmExpanded.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMExpanding_2": {
            "nodeType": "SfMExpanding",
            "version": "2.8",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "fd82a87cd1a262e2cdac7803232b840647653728",
            "inputs": {
                "input": "rel/\u00e91.json",
                "tracksFilename": "",
                "meshFilename": "/data/x3",
                "localizerEstimatorMaxIterations": 8,
                "localizerEstimatorError": -1.5,
                "enableDepthPrior": false,
                "ignoreMultiviewOnPrior": true,
                "lockScenePreviouslyReconstructed": true,
                "useLocalBA": false,
                "useTemporalConstraint": true,
                "tscPositionWeight": 2.5e-07,
                "tscOrientationWeight": 12.5,
                "tscC0positionWeight": 1e-05,
                "tscC1positionWeight": 14.5,
                "tscC2positionWeight": 1e+16,
                "tscC0orientationWeight": 16.5,
                "tscC1orientationWeight": -1.5,
                "tscC2orientationWeight": 18.5,
                "tscLand2ViewsRegWeight": 0.30000000000000004,
                "tscTrajLengthRegWeight": 20.5,
                "localBAGraphDistance": 127,
                "nbFirstUnstableCameras": 134,
                "maxImagesPerGroup": 141,
                "bundleAdjustmentMaxOutliers": 148,
                "weakResectionSize": 155,
                "minNumberOfObservationsForTriangulation": 162,
                "minAngleForTriangulation": 1e+16,
                "minAngleForLandmark": 28.5,
                "maxReprojectionError": -1.5,
                "maxTriangulationError": 30.5,
                "maxIterationCount": 197,
                "lockAllIntrinsics": true,
                "enableStructureRefinement": false,
                "enableObservationsWeighting": true,
                "lossParameter": 2.5e-07,
                "minNbCamerasToRefinePrincipalPoint": 232,
                "useRigConstraint": false,
                "rigMinNbCamerasForCalibration": 246,
                "randomSeed": 253,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmExpanded.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMExpanding_3": {
            "nodeType": "SfMExpanding",
            "version": "2.8",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c4795b75712c0a186de4af0c9c129745e4099f2b",
            "inputs": {
                "input": "{SfMColorizing_2.input}",
                "tracksFilename": "{SfMColorizing_2.output}",
                "meshFilename": "{SfMDataIntersection_2.input}",
                "localizerEstimatorMaxIterations": 50000,
                "localizerEstimatorError": 0.0,
                "enableDepthPrior": true,
                "ignoreMultiviewOnPrior": false,
                "lockScenePreviouslyReconstructed": false,
                "useLocalBA": true,
                "useTemporalConstraint": false,
                "tscPositionWeight": 10.0,
                "tscOrientationWeight": 10.0,
                "tscC0positionWeight": 0.0,
                "tscC1positionWeight": 1.0,
                "tscC2positionWeight": 1.0,
                "tscC0orientationWeight": 0.0,
                "tscC1orientationWeight": 1.0,
                "tscC2orientationWeight": 1.0,
                "tscLand2ViewsRegWeight": 0.0,
                "tscTrajLengthRegWeight": 0.0,
                "localBAGraphDistance": 1,
                "nbFirstUnstableCameras": 30,
                "maxImagesPerGroup": 30,
                "bundleAdjustmentMaxOutliers": 50,
                "weakResectionSize": 100,
                "minNumberOfObservationsForTriangulation": 2,
                "minAngleForTriangulation": 3.0,
                "minAngleForLandmark": 2.0,
                "maxReprojectionError": 4.0,
                "maxTriangulationError": 8.0,
                "maxIterationCount": 50,
                "lockAllIntrinsics": false,
                "enableStructureRefinement": true,
                "enableObservationsWeighting": false,
                "lossParameter": 16.0,
                "minNbCamerasToRefinePrincipalPoint": 3,
                "useRigConstraint": true,
                "rigMinNbCamerasForCalibration": 20,
                "randomSeed": 5489,
                "verboseLevel": "{SfMColorizing_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmExpanded.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMFilter_1": {
            "nodeType": "SfMFilter",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "553f1111d81451534e609cfd066b5cf715c8a2e1",
            "inputs": {
                "inputFile": "",
                "expression": "True",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputSfMData_selected": "{nodeCacheFolder}/selectedSfmData.usda",
                "outputSfMData_unselected": "{nodeCacheFolder}/unselectedSfmData.usda"
            }
        },
        "SfMFilter_2": {
            "nodeType": "SfMFilter",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3f72e93fb93382cb8b6807494823c3716d2fa53a",
            "inputs": {
                "inputFile": "rel/\u00e91.json",
                "expression": "\u00e9\n2",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputSfMData_selected": "{nodeCacheFolder}/selectedSfmData.usda",
                "outputSfMData_unselected": "{nodeCacheFolder}/unselectedSfmData.usda"
            }
        },
        "SfMFilter_3": {
            "nodeType": "SfMFilter",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a5897020ce196543b970397ff659505e873d3f51",
            "inputs": {
                "inputFile": "{SfMDataIntersection_2.input}",
                "expression": "{SfMDistances_2.A}",
                "verboseLevel": "{SfMDataIntersection_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "outputSfMData_selected": "{nodeCacheFolder}/selectedSfmData.usda",
                "outputSfMData_unselected": "{nodeCacheFolder}/unselectedSfmData.usda"
            }
        },
        "SfMLandmarksRemapping_1": {
            "nodeType": "SfMLandmarksRemapping",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3864dd6c99037ddd5be48fd2866e6241eda7d76a",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMLandmarksRemapping_2": {
            "nodeType": "SfMLandmarksRemapping",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "cc5afc051e323cd3417cf2c2d7dc2746ec1d7c42",
            "inputs": {
                "input": "rel/\u00e91.json",
                "tracksFilename": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMLandmarksRemapping_3": {
            "nodeType": "SfMLandmarksRemapping",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "95689a4b93ee6f2f2f9745d18f6b235731450533",
            "inputs": {
                "input": "{SfMDistances_2.input}",
                "tracksFilename": "{SfMExpanding_2.input}",
                "verboseLevel": "{SfMDistances_2.objectType}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMMerge_1": {
            "nodeType": "SfMMerge",
            "version": "3.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5133668b2af7d5d98961da2db5711602796a1206",
            "inputs": {
                "inputs": [],
                "method": "simple_copy",
                "ignoreDuplicates": false,
                "matchesFolders": [],
                "describerTypes": [
                    "dspsift"
                ],
                "fileExt": "usda",
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.{fileExtValue}"
            }
        },
        "SfMMerge_2": {
            "nodeType": "SfMMerge",
            "version": "3.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9bb8ec8b06f156fe10a82f8fc0457ba5e273856f",
            "inputs": {
                "inputs": [
                    "rel/\u00e91.json",
                    ""
                ],
                "method": "from_landmarks",
                "ignoreDuplicates": true,
                "matchesFolders": [
                    "rel/\u00e95.json",
                    ""
                ],
                "describerTypes": [
                    "cctag3"
                ],
                "fileExt": "abc",
                "randomSeed": 43,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.{fileExtValue}"
            }
        },
        "SfMMerge_3": {
            "nodeType": "SfMMerge",
            "version": "3.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "0d01c9b87abb2da5ec8ce9cca1b6c73ceb85ec6a",
            "inputs": {
                "inputs": [
                    "{SfMLandmarksRemapping_2.output}"
                ],
                "method": "{SfMExpanding_2.verboseLevel}",
                "ignoreDuplicates": "{SfMExpanding_2.enableDepthPrior}",
                "matchesFolders": [
                    "{SfMLandmarksRemapping_2.output}"
                ],
                "describerTypes": [
                    "dspsift"
                ],
                "fileExt": "{SfMFilter_2.verboseLevel}",
                "randomSeed": "{SfMExpanding_2.localizerEstimatorMaxIterations}",
                "verboseLevel": "{SfMLandmarksRemapping_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.{fileExtValue}"
            }
        },
        "SfMPoseFlattening_1": {
            "nodeType": "SfMPoseFlattening",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "55b8bb5bd409be55743c6c48f5c1ef98e339ebd8",
            "inputs": {
                "input": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMPoseFlattening_2": {
            "nodeType": "SfMPoseFlattening",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8afdedb2b0ef19cc75fadaf7446f10f057b7d1fd",
            "inputs": {
                "input": "rel/\u00e91.json",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMPoseFlattening_3": {
            "nodeType": "SfMPoseFlattening",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "94c56b635d062c05c4731ebacc62c7291809dc83",
            "inputs": {
                "input": "{SfMFilter_2.inputFile}",
                "verboseLevel": "{SfMFilter_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMPoseInjecting_1": {
            "nodeType": "SfMPoseInjecting",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "15da5174505d12094437f1d19a9c60692a6ce28b",
            "inputs": {
                "input": "",
                "posesFilename": "",
                "framerate": 24.0,
                "rotationFormat": "EulerZXY",
                "offset": 0,
                "lockPoses": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMPoseInjecting_2": {
            "nodeType": "SfMPoseInjecting",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e373a5a1b9fe5ca2f8849e12ecc369d088eb0b0d",
            "inputs": {
                "input": "rel/\u00e91.json",
                "posesFilename": "",
                "framerate": 1e+16,
                "rotationFormat": "EulerZXY",
                "offset": 15,
                "lockPoses": true,
                "verboseLevel": "error"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMPoseInjecting_3": {
            "nodeType": "SfMPoseInjecting",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b0abb5bcc842a9b24eba9f143341fe6fa285d5ba",
            "inputs": {
                "input": "{SfMLandmarksRemapping_2.input}",
                "posesFilename": "{SfMLandmarksRemapping_2.tracksFilename}",
                "framerate": 24.0,
                "rotationFormat": "{SfMLandmarksRemapping_2.verboseLevel}",
                "offset": "{SfMMerge_2.randomSeed}",
                "lockPoses": false,
                "verboseLevel": "{SfMMerge_2.method}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMRigApplying_1": {
            "nodeType": "SfMRigApplying",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "67ffcf6b26b3274254b53fee44c4e9c618434818",
            "inputs": {
                "input": "",
                "rig": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMRigApplying_2": {
            "nodeType": "SfMRigApplying",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b2e3550a2e4b6bce057c642366ef36c4c7ee7257",
            "inputs": {
                "input": "rel/\u00e91.json",
                "rig": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMRigApplying_3": {
            "nodeType": "SfMRigApplying",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "337274e548c650acc4ab531e0097a6b3526c9bd6",
            "inputs": {
                "input": "{SfMMerge_2.output}",
                "rig": "{SfMPoseFlattening_2.input}",
                "verboseLevel": "{SfMMerge_2.method}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMSplitReconstructed_1": {
            "nodeType": "SfMSplitReconstructed",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "445c157632d24c492efb4b587c2c69c14b1cac76",
            "inputs": {
                "input": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "reconstructedOutput": "{nodeCacheFolder}/sfmReconstructed.usda",
                "notReconstructedOutput": "{nodeCacheFolder}/sfmNonReconstructed.usda"
            }
        },
        "SfMSplitReconstructed_2": {
            "nodeType": "SfMSplitReconstructed",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "48e98db696dd82ad59d79cc0d61e391522056d1b",
            "inputs": {
                "input": "rel/\u00e91.json",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "reconstructedOutput": "{nodeCacheFolder}/sfmReconstructed.usda",
                "notReconstructedOutput": "{nodeCacheFolder}/sfmNonReconstructed.usda"
            }
        },
        "SfMSplitReconstructed_3": {
            "nodeType": "SfMSplitReconstructed",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "48e98db696dd82ad59d79cc0d61e391522056d1b",
            "inputs": {
                "input": "{SfMPoseFlattening_2.input}",
                "verboseLevel": "{SfMPoseFlattening_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "reconstructedOutput": "{nodeCacheFolder}/sfmReconstructed.usda",
                "notReconstructedOutput": "{nodeCacheFolder}/sfmNonReconstructed.usda"
            }
        },
        "SfMSurveyInjecting_1": {
            "nodeType": "SfMSurveyInjecting",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b67fb1f332b2fc7b77a6a61cfad307e6a07325c1",
            "inputs": {
                "input": "",
                "surveyFilename": "",
                "offset": -1,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMSurveyInjecting_2": {
            "nodeType": "SfMSurveyInjecting",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "52c2cd31add6d0384626ae57bb5a9a8e7d67a96b",
            "inputs": {
                "input": "rel/\u00e91.json",
                "surveyFilename": "",
                "offset": 1,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMSurveyInjecting_3": {
            "nodeType": "SfMSurveyInjecting",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "74c3f06b066d3a5ed22073921a008d8056c25459",
            "inputs": {
                "input": "{SfMPoseInjecting_2.input}",
                "surveyFilename": "{SfMPoseInjecting_2.posesFilename}",
                "offset": "{SfMPoseInjecting_2.offset}",
                "verboseLevel": "{SfMPoseInjecting_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMTemporalFiltering_1": {
            "nodeType": "SfMTemporalFiltering",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "795628d1be977a9b75f498105c91f4f53ed95bd3",
            "inputs": {
                "input": "",
                "filterPosition": true,
                "filterRotation": true,
                "iterationCount": 100,
                "scaleFactor": 3,
                "limitReprojError": false,
                "maxErrorIncreasePos": 0.1,
                "maxErrorIncreaseRot": 0.1,
                "minIterationCount": 50,
                "minScaleFactor": 3,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmFiltered.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTemporalFiltering_2": {
            "nodeType": "SfMTemporalFiltering",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c4a26c24ecffe81255710eb9f886f7cc24cae6e3",
            "inputs": {
                "input": "rel/\u00e91.json",
                "filterPosition": false,
                "filterRotation": false,
                "iterationCount": 8,
                "scaleFactor": 15,
                "limitReprojError": true,
                "maxErrorIncreasePos": 0.30000000000000004,
                "maxErrorIncreaseRot": 8.5,
                "minIterationCount": 43,
                "minScaleFactor": 50,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmFiltered.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTemporalFiltering_3": {
            "nodeType": "SfMTemporalFiltering",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "3f0cedb707d8d134b8447d35193ae8ab265a7c09",
            "inputs": {
                "input": "{SfMRigApplying_2.input}",
                "filterPosition": true,
                "filterRotation": true,
                "iterationCount": "{SfMSurveyInjecting_2.offset}",
                "scaleFactor": 3,
                "limitReprojError": false,
                "maxErrorIncreasePos": 0.1,
                "maxErrorIncreaseRot": 0.1,
                "minIterationCount": 50,
                "minScaleFactor": 3,
                "verboseLevel": "{SfMRigApplying_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmFiltered.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMToRig_1": {
            "nodeType": "SfMToRig",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "cf531cdf713eb98bf0f6d595f013ecca10d73a74",
            "inputs": {
                "input": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMToRig_2": {
            "nodeType": "SfMToRig",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c93ed18e5caa586e2a07b66f23e9b43cac5eaaf3",
            "inputs": {
                "input": "rel/\u00e91.json",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMToRig_3": {
            "nodeType": "SfMToRig",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "c93ed18e5caa586e2a07b66f23e9b43cac5eaaf3",
            "inputs": {
                "input": "{SfMSplitReconstructed_2.input}",
                "verboseLevel": "{SfMSplitReconstructed_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "SfMTransfer_1": {
            "nodeType": "SfMTransfer",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ecffc8165e37575ba482c3edf146fb00208708dd",
            "inputs": {
                "input": "",
                "reference": "",
                "method": "from_viewid",
                "fileMatchingPattern": ".*\\/(.*?)\\.\\w{3}",
                "metadataMatchingList": [],
                "transferPoses": true,
                "transferIntrinsics": true,
                "transferLandmarks": true,
                "transferSurveyPoints": true,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTransfer_2": {
            "nodeType": "SfMTransfer",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "0780615e6a612306014de8ec7ae9f591a4168ec6",
            "inputs": {
                "input": "rel/\u00e91.json",
                "reference": "",
                "method": "from_poseid",
                "fileMatchingPattern": "x y 4",
                "metadataMatchingList": [
                    "rel/\u00e95.json",
                    ""
                ],
                "transferPoses": false,
                "transferIntrinsics": false,
                "transferLandmarks": false,
                "transferSurveyPoints": false,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/\u00e91.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTransfer_3": {
            "nodeType": "SfMTransfer",
            "version": "2.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "d2c52520c4fd1bfdbfd70dd92405de04963c0e60",
            "inputs": {
                "input": "{SfMSurveyInjecting_2.input}",
                "reference": "{SfMSurveyInjecting_2.surveyFilename}",
                "method": "{SfMSurveyInjecting_2.verboseLevel}",
                "fileMatchingPattern": ".*\\/(.*?)\\.\\w{3}",
                "metadataMatchingList": [
                    "{SfMToRig_2.output}"
                ],
                "transferPoses": "{SfMTemporalFiltering_2.filterPosition}",
                "transferIntrinsics": "{SfMTemporalFiltering_2.filterRotation}",
                "transferLandmarks": "{SfMTemporalFiltering_2.limitReprojError}",
                "transferSurveyPoints": true,
                "verboseLevel": "{SfMTemporalFiltering_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/\u00e91.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTransform_1": {
            "nodeType": "SfMTransform",
            "version": "3.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5bbd87db8347b01e4ac3d0096f84bdd281e2eae7",
            "inputs": {
                "input": "",
                "method": "auto",
                "lineUp": "",
                "tracksFile": "",
                "objectFile": "",
                "transformation": "",
                "manualTransform": {
                    "manualTranslation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "manualRotation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "manualScale": 1.0
                },
                "landmarksDescriberTypes": [
                    "sift",
                    "dspsift",
                    "akaze"
                ],
                "scale": 1.0,
                "markers": [],
                "applyScale": true,
                "applyRotation": true,
                "applyTranslation": true,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfmData.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTransform_2": {
            "nodeType": "SfMTransform",
            "version": "3.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ae561aff714a67969376d74779757ce2433fa3c2",
            "inputs": {
                "input": "rel/\u00e91.json",
                "method": "auto",
                "lineUp": "/data/x3",
                "tracksFile": "/data/a b/d4.sfm",
                "objectFile": "rel/\u00e95.json",
                "transformation": "\u00e9\n6",
                "manualTransform": {
                    "manualTranslation": {
                        "x": 0.30000000000000004,
                        "y": 8.5,
                        "z": 123456.789
                    },
                    "manualRotation": {
                        "x": 10.5,
                        "y": 2.5e-07,
                        "z": 12.5
                    },
                    "manualScale": 1e-05
                },
                "landmarksDescriberTypes": [
                    "unknown",
                    "sift"
                ],
                "scale": 1e+16,
                "markers": [
                    {
                        "markerId": 92,
                        "markerCoord": {
                            "x": -1.5,
                            "y": 18.5,
                            "z": 0.30000000000000004
                        }
                    },
                    {
                        "markerId": 120,
                        "markerCoord": {
                            "x": 123456.789,
                            "y": 22.5,
                            "z": 2.5e-07
                        }
                    }
                ],
                "applyScale": false,
                "applyRotation": false,
                "applyTranslation": false,
                "randomSeed": 169,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/\u00e91.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTransform_3": {
            "nodeType": "SfMTransform",
            "version": "3.3",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "55da20611e608ed1a14edfff3b007e92b2f52da2",
            "inputs": {
                "input": "{SfMTemporalFiltering_2.input}",
                "method": "{SfMTemporalFiltering_2.verboseLevel}",
                "lineUp": "{SfMTemporalFiltering_2.output}",
                "tracksFile": "{SfMTemporalFiltering_2.outputViewsAndPoses}",
                "objectFile": "{SfMToRig_2.input}",
                "transformation": "{SfMTransfer_2.fileMatchingPattern}",
                "manualTransform": {
                    "manualTranslation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "manualRotation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "manualScale": 1.0
                },
                "landmarksDescriberTypes": [
                    "sift",
                    "dspsift",
                    "akaze"
                ],
                "scale": "{SfMTemporalFiltering_2.maxErrorIncreasePos}",
                "markers": [],
                "applyScale": "{SfMTemporalFiltering_2.filterPosition}",
                "applyRotation": "{SfMTemporalFiltering_2.filterRotation}",
                "applyTranslation": "{SfMTemporalFiltering_2.limitReprojError}",
                "randomSeed": "{SfMTemporalFiltering_2.iterationCount}",
                "verboseLevel": "{SfMToRig_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/\u00e91.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTriangulating_1": {
            "nodeType": "SfMTriangulating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "dd1a5ed3315fea320c5a004b3b721c9345e6b8af",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "minNumberOfObservationsForTriangulation": 2,
                "minAngleForTriangulation": 3.0,
                "maxTriangulationError": 8.0,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "SfMTriangulating_2": {
            "nodeType": "SfMTriangulating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "299cdd2b93e7ba3303a2ed7cb8135441a4e88014",
            "inputs": {
                "input": "rel/\u00e91.json",
                "tracksFilename": "",
                "minNumberOfObservationsForTriangulation": 1,
                "minAngleForTriangulation": 4.5,
                "maxTriangulationError": -1.5,
                "randomSeed": 22,
                "verboseLevel": "error"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "SfMTriangulating_3": {
            "nodeType": "SfMTriangulating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9af290d9874f0af7bc51d545e753303fb3434c62",
            "inputs": {
                "input": "{SfMToRig_2.input}",
                "tracksFilename": "{SfMToRig_2.output}",
                "minNumberOfObservationsForTriangulation": "{SfMTransform_2.randomSeed}",
                "minAngleForTriangulation": "{SfMTransform_2.scale}",
                "maxTriangulationError": 8.0,
                "randomSeed": 5489,
                "verboseLevel": "{SfMToRig_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "SfMTriangulation_1": {
            "nodeType": "SfMTriangulation",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "501b5cd0ebfaa6aa95ae451d49a4d03be055c5c8",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "matchesFolders": [],
                "describerTypes": [
                    "dspsift"
                ],
                "maxNumberOfMatches": 0,
                "minNumberOfMatches": 0,
                "minNumberOfObservationsForTriangulation": 2,
                "minAngleForTriangulation": 3.0,
                "minAngleForLandmark": 2.0,
                "useRigConstraint": true,
                "rigMinNbCamerasForCalibration": 20,
                "computeStructureColor": true,
                "interFileExtension": ".usda",
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "SfMTriangulation_2": {
            "nodeType": "SfMTriangulation",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "02312aee70baaaa261e6e0dc456b898876a326b1",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "matchesFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "describerTypes": [],
                "maxNumberOfMatches": 29,
                "minNumberOfMatches": 36,
                "minNumberOfObservationsForTriangulation": 43,
                "minAngleForTriangulation": 10.5,
                "minAngleForLandmark": 2.5e-07,
                "useRigConstraint": false,
                "rigMinNbCamerasForCalibration": 71,
                "computeStructureColor": false,
                "interFileExtension": ".abc",
                "randomSeed": 92,
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "SfMTriangulation_3": {
            "nodeType": "SfMTriangulation",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "82058934ec569c12105ce4da333d025a0771ae3f",
            "inputs": {
                "input": "{SfMTransfer_2.input}",
                "featuresFolders": "{SfMTransfer_2.metadataMatchingList}",
                "matchesFolders": [
                    "{SfMTriangulating_2.output}"
                ],
                "describerTypes": "{SfMTransform_2.landmarksDescriberTypes}",
                "maxNumberOfMatches": "{SfMTransform_2.randomSeed}",
                "minNumberOfMatches": "{SfMTriangulating_2.minNumberOfObservationsForTriangulation}",
                "minNumberOfObservationsForTriangulation": "{SfMTriangulating_2.randomSeed}",
                "minAngleForTriangulation": "{SfMTransform_2.scale}",
                "minAngleForLandmark": "{SfMTriangulating_2.minAngleForTriangulation}",
                "useRigConstraint": "{SfMTransform_2.applyScale}",
                "rigMinNbCamerasForCalibration": 20,
                "computeStructureColor": "{SfMTransform_2.applyRotation}",
                "interFileExtension": "{SfMTransfer_2.method}",
                "randomSeed": 5489,
                "verboseLevel": "{SfMTransfer_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "SketchfabUpload_1": {
            "nodeType": "SketchfabUpload",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a910e2e0fdd5b65595fd0d3a8a4ba8336f9c8ec5",
            "inputs": {
                "inputFiles": [],
                "apiToken": "",
                "title": "",
                "description": "",
                "license": "CC Attribution",
                "tags": [],
                "category": "none",
                "isPublished": false,
                "isInspectable": true,
                "isPrivate": false,
                "password": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "SketchfabUpload_2": {
            "nodeType": "SketchfabUpload",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "02176a0cc428959706a9e5b0e7f4c49bd2382f1f",
            "inputs": {
                "inputFiles": [
                    "rel/\u00e91.json",
                    ""
                ],
                "apiToken": "",
                "title": "x y 4",
                "description": "it's \"5\"",
                "license": "CC Attribution",
                "tags": [
                    "it's \"7\"",
                    "\u00e9\n8"
                ],
                "category": "food-drink",
                "isPublished": true,
                "isInspectable": false,
                "isPrivate": true,
                "password": "it's \"13\"",
                "verboseLevel": "warning"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "SketchfabUpload_3": {
            "nodeType": "SketchfabUpload",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "f8989bdd226d237900dbe0fd6e131633b02f29b6",
            "inputs": {
                "inputFiles": "{SfMTriangulation_2.featuresFolders}",
                "apiToken": "",
                "title": "",
                "description": "",
                "license": "{SfMTransform_2.method}",
                "tags": [],
                "category": "{SfMTransform_2.verboseLevel}",
                "isPublished": "{SfMTransform_2.applyScale}",
                "isInspectable": "{SfMTransform_2.applyRotation}",
                "isPrivate": "{SfMTransform_2.applyTranslation}",
                "password": "",
                "verboseLevel": "{SfMTriangulating_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {}
        },
        "SphereDetection_1": {
            "nodeType": "SphereDetection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e05ebaf2a692d53a9b322c11fe6cf735670d03c3",
            "inputs": {
                "input": "",
                "modelPath": "${ALICEVISION_SPHERE_DETECTION_MODEL}",
                "autoDetect": false,
                "sphereShape": {
                    "userName": "",
                    "userColor": "#2a82da",
                    "geometry": {
                        "center": {
                            "x": {},
                            "y": {}
                        },
                        "radius": {}
                    }
                },
                "sphereFile": "",
                "fillMissingSpheres": false,
                "minScore": 0.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/detection.json"
            }
        },
        "SphereDetection_2": {
            "nodeType": "SphereDetection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4bb31f9498d31515a230b2e34159b9f2a40e6b0a",
            "inputs": {
                "input": "rel/\u00e91.json",
                "modelPath": "",
                "autoDetect": true,
                "sphereShape": {
                    "userName": "x y 4",
                    "userColor": "it's \"5\"",
                    "geometry": {
                        "center": {
                            "x": {},
                            "y": {}
                        },
                        "radius": {}
                    }
                },
                "sphereFile": "",
                "fillMissingSpheres": true,
                "minScore": 8.5,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/detection.json"
            }
        },
        "SphereDetection_3": {
            "nodeType": "SphereDetection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "eff88e18c35f5bef8ecb4ecee4f2cd222054eb9e",
            "inputs": {
                "input": "{SfMTriangulating_2.input}",
                "modelPath": "{SfMTriangulating_2.tracksFilename}",
                "autoDetect": "{SfMTriangulation_2.useRigConstraint}",
                "sphereShape": {
                    "userName": "",
                    "userColor": "#2a82da",
                    "geometry": {
                        "center": {
                            "x": {},
                            "y": {}
                        },
                        "radius": {}
                    }
                },
                "sphereFile": "{SfMTriangulating_2.output}",
                "fillMissingSpheres": "{SfMTriangulation_2.computeStructureColor}",
                "minScore": "{SfMTriangulating_2.minAngleForTriangulation}",
                "verboseLevel": "{SfMTriangulating_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/detection.json"
            }
        },
        "SphereDetection_4": {
            "nodeType": "SphereDetection",
            "version": "2.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "83900b390e411ed71eeecd996a95a6f69e3d2b3e",
            "inputs": {
                "input": "",
                "modelPath": "${ALICEVISION_SPHERE_DETECTION_MODEL}",
                "autoDetect": false,
                "sphereShape": {
                    "userName": "",
                    "userColor": "#2a82da",
                    "geometry": {
                        "center": {
                            "x": {
                                "10": 1e+16,
                                "9": -1.5
                            },
                            "y": {
                                "10": 0.30000000000000004,
                                "9": 123456.789
                            }
                        },
                        "radius": {
                            "10": 2.5e-07,
                            "9": 1e-05
                        }
                    }
                },
                "sphereFile": "",
                "fillMissingSpheres": false,
                "minScore": 0.0,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/detection.json"
            }
        },
        "Split360Images_1": {
            "nodeType": "Split360Images",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b5b178779be706702f7b79ae4d08234ddb58aac7",
            "inputs": {
                "input": "",
                "splitMode": "equirectangular",
                "dualFisheyeGroup": {
                    "dualFisheyeOffsetPresetX": "center",
                    "dualFisheyeOffsetPresetY": "center",
                    "dualFisheyeCameraModel": "fisheye4"
                },
                "equirectangularGroup": {
                    "equirectangularNbSplits": 2,
                    "equirectangularSplitResolution": 1200,
                    "equirectangularPreviewMode": false,
                    "fov": 110.0
                },
                "extension": "",
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/rig.sfm"
            }
        },
        "Split360Images_2": {
            "nodeType": "Split360Images",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "976a638272e744e209cace8390ac6e0ae6a3b770",
            "inputs": {
                "input": "rel/\u00e91.json",
                "splitMode": "equirectangular",
                "dualFisheyeGroup": {
                    "dualFisheyeOffsetPresetX": "center",
                    "dualFisheyeOffsetPresetY": "top",
                    "dualFisheyeCameraModel": "equidistant_r3"
                },
                "equirectangularGroup": {
                    "equirectangularNbSplits": 22,
                    "equirectangularSplitResolution": 29,
                    "equirectangularPreviewMode": true,
                    "fov": 123456.789
                },
                "extension": "",
                "verboseLevel": "trace"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/rig.sfm"
            }
        },
        "Split360Images_3": {
            "nodeType": "Split360Images",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "eb3bbbc984522d14157d6fa10efda63e059b46f0",
            "inputs": {
                "input": "{SfMTriangulation_2.input}",
                "splitMode": "{SfMTriangulation_2.interFileExtension}",
                "dualFisheyeGroup": {
                    "dualFisheyeOffsetPresetX": "center",
                    "dualFisheyeOffsetPresetY": "center",
                    "dualFisheyeCameraModel": "fisheye4"
                },
                "equirectangularGroup": {
                    "equirectangularNbSplits": 2,
                    "equirectangularSplitResolution": 1200,
                    "equirectangularPreviewMode": false,
                    "fov": 110.0
                },
                "extension": "{SfMTriangulation_2.verboseLevel}",
                "verboseLevel": "{SketchfabUpload_2.license}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/rig.sfm"
            }
        },
        "StructureFromMotion_1": {
            "nodeType": "StructureFromMotion",
            "version": "3.4",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1134d07ac7727c47acb207a6be5460acc0ccab68",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "matchesFolders": [],
                "describerTypes": [
                    "dspsift"
                ],
                "localizerEstimator": "acransac",
                "observationConstraint": "Scale",
                "localizerEstimatorMaxIterations": 50000,
                "localizerEstimatorError": 0.0,
                "lockScenePreviouslyReconstructed": false,
                "useLocalBA": true,
                "localBAGraphDistance": 1,
                "nbFirstUnstableCameras": 30,
                "maxImagesPerGroup": 30,
                "bundleAdjustmentMaxOutliers": 50,
                "maxNumberOfMatches": 0,
                "minNumberOfMatches": 0,
                "minInputTrackLength": 2,
                "minNumberOfObservationsForTriangulation": 2,
                "minAngleForTriangulation": 3.0,
                "minAngleForLandmark": 2.0,
                "maxReprojectionError": 4.0,
                "minAngleInitialPair": 5.0,
                "maxAngleInitialPair": 40.0,
                "useOnlyMatchesFromInputFolder": false,
                "useRigConstraint": true,
                "rigMinNbCamerasForCalibration": 20,
                "lockAllIntrinsics": false,
                "minNbCamerasToRefinePrincipalPoint": 3,
                "filterTrackForks": false,
                "computeStructureColor": true,
                "useAutoTransform": true,
                "initialPairA": "",
                "initialPairB": "",
                "interFileExtension": ".usda",
                "logIntermediateSteps": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "StructureFromMotion_2": {
            "nodeType": "StructureFromMotion",
            "version": "3.4",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "11be4b98a3504465a213cb79ada2b6000db436ee",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "matchesFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "describerTypes": [],
                "localizerEstimator": "lsmeds",
                "observationConstraint": "Basic",
                "localizerEstimatorMaxIterations": 43,
                "localizerEstimatorError": 10.5,
                "lockScenePreviouslyReconstructed": true,
                "useLocalBA": false,
                "localBAGraphDistance": 71,
                "nbFirstUnstableCameras": 78,
                "maxImagesPerGroup": 85,
                "bundleAdjustmentMaxOutliers": 92,
                "maxNumberOfMatches": 99,
                "minNumberOfMatches": 106,
                "minInputTrackLength": 113,
                "minNumberOfObservationsForTriangulation": 120,
                "minAngleForTriangulation": 123456.789,
                "minAngleForLandmark": 22.5,
                "maxReprojectionError": 2.5e-07,
                "minAngleInitialPair": 24.5,
                "maxAngleInitialPair": 1e-05,
                "useOnlyMatchesFromInputFolder": true,
                "useRigConstraint": false,
                "rigMinNbCamerasForCalibration": 176,
                "lockAllIntrinsics": true,
                "minNbCamerasToRefinePrincipalPoint": 190,
                "filterTrackForks": true,
                "computeStructureColor": false,
                "useAutoTransform": false,
                "initialPairA": "",
                "initialPairB": "/data/x35",
                "interFileExtension": ".abc",
                "logIntermediateSteps": true,
                "randomSeed": 246,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "StructureFromMotion_3": {
            "nodeType": "StructureFromMotion",
            "version": "3.4",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "60724327f01948c83b28b7acd4e1a87fee67992b",
            "inputs": {
                "input": "{SphereDetection_2.input}",
                "featuresFolders": "{SketchfabUpload_2.inputFiles}",
                "matchesFolders": [
                    "{Split360Images_2.outSfMData}"
                ],
                "describerTypes": [
                    "dspsift"
                ],
                "localizerEstimator": "{SketchfabUpload_2.license}",
                "observationConstraint": "{SketchfabUpload_2.category}",
                "localizerEstimatorMaxIterations": 50000,
                "localizerEstimatorError": "{SphereDetection_2.minScore}",
                "lockScenePreviouslyReconstructed": "{SketchfabUpload_2.isPublished}",
                "useLocalBA": "{SketchfabUpload_2.isInspectable}",
                "localBAGraphDistance": 1,
                "nbFirstUnstableCameras": 30,
                "maxImagesPerGroup": 30,
                "bundleAdjustmentMaxOutliers": 50,
                "maxNumberOfMatches": 0,
                "minNumberOfMatches": 0,
                "minInputTrackLength": 2,
                "minNumberOfObservationsForTriangulation": 2,
                "minAngleForTriangulation": 3.0,
                "minAngleForLandmark": 2.0,
                "maxReprojectionError": 4.0,
                "minAngleInitialPair": 5.0,
                "maxAngleInitialPair": 40.0,
                "useOnlyMatchesFromInputFolder": "{SketchfabUpload_2.isPrivate}",
                "useRigConstraint": "{SphereDetection_2.autoDetect}",
                "rigMinNbCamerasForCalibration": 20,
                "lockAllIntrinsics": false,
                "minNbCamerasToRefinePrincipalPoint": 3,
                "filterTrackForks": false,
                "computeStructureColor": true,
                "useAutoTransform": true,
                "initialPairA": "{SphereDetection_2.modelPath}",
                "initialPairB": "{SphereDetection_2.output}",
                "interFileExtension": "{SketchfabUpload_2.verboseLevel}",
                "logIntermediateSteps": false,
                "randomSeed": 5489,
                "verboseLevel": "{SphereDetection_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/sfm.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm",
                "extraInfoFolder": "{nodeCacheFolder}"
            }
        },
        "Texturing_1": {
            "nodeType": "Texturing",
            "version": "6.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a1974c3ac4795dbb385f2e763b7885515cb8aa27",
            "inputs": {
                "input": "",
                "imagesFolder": "",
                "normalsFolder": "",
                "inputMesh": "",
                "inputRefMesh": "",
                "textureSide": 8192,
                "downscale": 2,
                "outputMeshFileType": "obj",
                "colorMapping": {
                    "enable": true,
                    "colorMappingFileType": "exr"
                },
                "bumpMapping": {
                    "enable": true,
                    "bumpType": "Normal",
                    "normalFileType": "exr",
                    "heightFileType": "exr"
                },
                "displacementMapping": {
                    "enable": true,
                    "displacementMappingFileType": "exr"
                },
                "unwrapMethod": "Basic",
                "useUDIM": true,
                "fillHoles": false,
                "padding": 5,
                "multiBandDownscale": 4,
                "multiBandNbContrib": {
                    "high": 1,
                    "midHigh": 5,
                    "midLow": 10,
                    "low": 0
                },
                "useScore": true,
                "bestScoreThreshold": 0.1,
                "angleHardThreshold": 90.0,
                "workingColorSpace": "sRGB",
                "outputColorSpace": "AUTO",
                "correctEV": true,
                "forceVisibleByAllVertices": false,
                "flipNormals": false,
                "visibilityRemappingMethod": "PullPush",
                "subdivisionTargetRatio": 0.8,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputMesh": "{nodeCacheFolder}/texturedMesh.{outputMeshFileTypeValue}",
                "outputMaterial": "{nodeCacheFolder}/texturedMesh.mtl",
                "outputTextures": "{nodeCacheFolder}/texture_*.exr"
            }
        },
        "Texturing_2": {
            "nodeType": "Texturing",
            "version": "6.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "6a632ccab2dde2db432dd1fb6d60965bc4e7bc5d",
            "inputs": {
                "input": "rel/\u00e91.json",
                "imagesFolder": "",
                "normalsFolder": "/data/x3",
                "inputMesh": "/data/a b/d4.sfm",
                "inputRefMesh": "rel/\u00e95.json",
                "textureSide": 2048,
                "downscale": 8,
                "outputMeshFileType": "obj",
                "colorMapping": {
                    "enable": false,
                    "colorMappingFileType": "tiff"
                },
                "bumpMapping": {
                    "enable": false,
                    "bumpType": "Height",
                    "normalFileType": "png",
                    "heightFileType": "exr"
                },
                "displacementMapping": {
                    "enable": false,
                    "displacementMappingFileType": "exr"
                },
                "unwrapMethod": "ABF",
                "useUDIM": false,
                "fillHoles": true,
                "padding": 120,
                "multiBandDownscale": 127,
                "multiBandNbContrib": {
                    "high": 134,
                    "midHigh": 141,
                    "midLow": 148,
                    "low": 155
                },
                "useScore": false,
                "bestScoreThreshold": 1e+16,
                "angleHardThreshold": 28.5,
                "workingColorSpace": "ARRI LogC3 (EI800)",
                "outputColorSpace": "Linear ARRI Wide Gamut 4",
                "correctEV": false,
                "forceVisibleByAllVertices": true,
                "flipNormals": true,
                "visibilityRemappingMethod": "PullPush",
                "subdivisionTargetRatio": 2.5e-07,
                "verboseLevel": "fatal"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputMesh": "{nodeCacheFolder}/texturedMesh.{outputMeshFileTypeValue}",
                "outputMaterial": "{nodeCacheFolder}/texturedMesh.mtl",
                "outputTextures": ""
            }
        },
        "Texturing_3": {
            "nodeType": "Texturing",
            "version": "6.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "cd7b77888afac47ba5fb7449bbf10dd66a07bb6c",
            "inputs": {
                "input": "{SphereDetection_2.input}",
                "imagesFolder": "{SphereDetection_2.modelPath}",
                "normalsFolder": "{SphereDetection_2.output}",
                "inputMesh": "{Split360Images_2.input}",
                "inputRefMesh": "{Split360Images_2.output}",
                "textureSide": "{SphereDetection_2.verboseLevel}",
                "downscale": "{Split360Images_2.splitMode}",
                "outputMeshFileType": "{Split360Images_2.extension}",
                "colorMapping": {
                    "enable": true,
                    "colorMappingFileType": "exr"
                },
                "bumpMapping": {
                    "enable": true,
                    "bumpType": "Normal",
                    "normalFileType": "exr",
                    "heightFileType": "exr"
                },
                "displacementMapping": {
                    "enable": true,
                    "displacementMappingFileType": "exr"
                },
                "unwrapMethod": "{Split360Images_2.verboseLevel}",
                "useUDIM": "{SphereDetection_2.autoDetect}",
                "fillHoles": "{StructureFromMotion_2.lockScenePreviouslyReconstructed}",
                "padding": "{StructureFromMotion_2.localizerEstimatorMaxIterations}",
                "multiBandDownscale": "{StructureFromMotion_2.localBAGraphDistance}",
                "multiBandNbContrib": {
                    "high": 1,
                    "midHigh": 5,
                    "midLow": 10,
                    "low": 0
                },
                "useScore": "{StructureFromMotion_2.useLocalBA}",
                "bestScoreThreshold": "{SphereDetection_2.minScore}",
                "angleHardThreshold": "{StructureFromMotion_2.localizerEstimatorError}",
                "workingColorSpace": "{StructureFromMotion_2.localizerEstimator}",
                "outputColorSpace": "{StructureFromMotion_2.observationConstraint}",
                "correctEV": "{StructureFromMotion_2.useOnlyMatchesFromInputFolder}",
                "forceVisibleByAllVertices": "{StructureFromMotion_2.useRigConstraint}",
                "flipNormals": "{StructureFromMotion_2.lockAllIntrinsics}",
                "visibilityRemappingMethod": "{StructureFromMotion_2.interFileExtension}",
                "subdivisionTargetRatio": "{StructureFromMotion_2.minAngleForTriangulation}",
                "verboseLevel": "{StructureFromMotion_2.verboseLevel}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}",
                "outputMesh": "{nodeCacheFolder}/texturedMesh.{outputMeshFileTypeValue}",
                "outputMaterial": "{nodeCacheFolder}/texturedMesh.mtl",
                "outputTextures": "{nodeCacheFolder}/texture_*.exr"
            }
        },
        "TracksBuilding_1": {
            "nodeType": "TracksBuilding",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "7222ce1b98dd48f8af876fc3219167c29a592601",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "matchesFolders": [],
                "describerTypes": [
                    "dspsift"
                ],
                "minInputTrackLength": 2,
                "useOnlyMatchesFromInputFolder": false,
                "filterTrackForks": false,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "TracksBuilding_2": {
            "nodeType": "TracksBuilding",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e105ff74082a0ff8b19a99ef91c43656c0e87dcd",
            "inputs": {
                "input": "rel/\u00e91.json",
                "featuresFolders": [
                    "",
                    "/data/x3"
                ],
                "matchesFolders": [
                    "/data/a b/d4.sfm",
                    "rel/\u00e95.json"
                ],
                "describerTypes": [],
                "minInputTrackLength": 29,
                "useOnlyMatchesFromInputFolder": true,
                "filterTrackForks": true,
                "verboseLevel": "debug"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "TracksBuilding_3": {
            "nodeType": "TracksBuilding",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "11f410e181dd6c3453615629321a4dc5e63c0727",
            "inputs": {
                "input": "{Split360Images_2.input}",
                "featuresFolders": "{StructureFromMotion_2.featuresFolders}",
                "matchesFolders": "{StructureFromMotion_2.matchesFolders}",
                "describerTypes": "{StructureFromMotion_2.describerTypes}",
                "minInputTrackLength": "{StructureFromMotion_2.localizerEstimatorMaxIterations}",
                "useOnlyMatchesFromInputFolder": "{StructureFromMotion_2.lockScenePreviouslyReconstructed}",
                "filterTrackForks": "{StructureFromMotion_2.useLocalBA}",
                "verboseLevel": "{Split360Images_2.splitMode}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "TracksMerging_1": {
            "nodeType": "TracksMerging",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "1b417d7c1526119940c54425c6f010cbdfa882a4",
            "inputs": {
                "inputs": [],
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracks.json"
            }
        },
        "TracksMerging_2": {
            "nodeType": "TracksMerging",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b67e9b967d53ee3e497095b8cc687bdbbb5d9e84",
            "inputs": {
                "inputs": [
                    "rel/\u00e91.json",
                    ""
                ],
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracks.json"
            }
        },
        "TracksMerging_3": {
            "nodeType": "TracksMerging",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9f1ee51310c9d937a8b467066b78503410f8c620",
            "inputs": {
                "inputs": "{StructureFromMotion_2.featuresFolders}",
                "verboseLevel": "{StructureFromMotion_2.localizerEstimator}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracks.json"
            }
        },
        "TracksSimulating_1": {
            "nodeType": "TracksSimulating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "973c443583a775d2f8e0309041a755677d58ed74",
            "inputs": {
                "input": "",
                "sigmaNoise": 0.0,
                "outlierRatio": 0.0,
                "outlierEpipolarRatio": 0.0,
                "randomNoiseVariancePerView": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "TracksSimulating_2": {
            "nodeType": "TracksSimulating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "7cbc777d252ab021bb1f970146b7ae3e20aa02e3",
            "inputs": {
                "input": "rel/\u00e91.json",
                "sigmaNoise": 2.5,
                "outlierRatio": 1e+16,
                "outlierEpipolarRatio": 4.5,
                "randomNoiseVariancePerView": true,
                "randomSeed": 22,
                "verboseLevel": "error"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "TracksSimulating_3": {
            "nodeType": "TracksSimulating",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "df8e10e03289cde1bd47e35392649322350e7ef2",
            "inputs": {
                "input": "{Texturing_2.input}",
                "sigmaNoise": "{Texturing_2.bestScoreThreshold}",
                "outlierRatio": "{Texturing_2.angleHardThreshold}",
                "outlierEpipolarRatio": "{Texturing_2.subdivisionTargetRatio}",
                "randomNoiseVariancePerView": "{Texturing_2.useUDIM}",
                "randomSeed": "{Texturing_2.padding}",
                "verboseLevel": "{Texturing_2.textureSide}"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}/tracksFile.json"
            }
        }
    }
}