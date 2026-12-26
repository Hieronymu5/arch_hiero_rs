/*
 * Voyago Travel: a full-featured Structurizr DSL sample.
 *
 * A fictional online travel agency that sells flights, hotels, cars and rail to consumers
 * and corporate customers. Its booking platform runs on Amazon Web Services, its loyalty
 * programme on Microsoft Azure, and its analytics on Google Cloud, so the deployment model
 * spans three clouds.
 *
 * The workspace exercises every part of the DSL that works without external files or code:
 * constants and variables, text blocks, line continuations, all three comment styles,
 * hierarchical identifiers, archetypes (element, group, relationship and default), nested
 * groups, custom elements, perspectives (static and block form), properties, URLs,
 * explicit/implicit/named relationships, "this", the !element, !elements, !relationship and
 * !relationships finders, three deployment environments with deployment groups, instance
 * ranges, health checks and -/> routing overrides, and every view type: system landscape,
 * system context, container, component, dynamic (ordered, parallel, with responses),
 * deployment, filtered, custom and image views, with animations, expressions, styles in
 * light and dark, installed themes, terminology and workspace configuration.
 *
 * The parts that need files or code on disk (!include, !docs, !adrs, !plugin, !script and
 * !components) are shown commented out at the place they would go.
 */

# Constants can't be redefined; variables can.
!const ORG "Voyago"
!const PRIMARY_REGION "eu-west-1"
!const SUPPORT_URL "https://voyago.example/support"
!var DR_REGION "us-west-2"
!var DR_REGION "us-east-1"

workspace "${ORG} Travel" "Online travel agency selling flights, hotels, cars and rail across three clouds." {

    // Restates the name and description given above, as their own properties.
    name "${ORG} Travel"
    description "Online travel agency selling flights, hotels, cars and rail across three clouds."

    // Identifiers are scoped to their parents: a container is voyago.booking, not booking.
    !identifiers hierarchical

    properties {
        "owner" "Architecture Guild"
        "classification" "Internal"
    }

    // Workspace documentation and decision records, from folders next to this file.
    # !docs docs
    # !adrs decisions adrtools

    model {
        !impliedRelationships true

        properties {
            // Lets nested groups be written as "Voyago/Digital".
            "structurizr.groupSeparator" "/"
        }

        archetypes {
            // Defaults: every relationship and person gets these unless it says otherwise.
            -> {
                tag "Synchronous"
            }
            person {
                tag "Human"
            }

            // Element archetypes, some extending others.
            internalSystem = softwareSystem {
                tag "${ORG} Internal"
                properties {
                    "cost-centre" "CC-1001"
                }
            }
            externalSystem = softwareSystem {
                tag "External"
                tags "Partner"
                perspectives {
                    "Vendor risk" "Reviewed annually by procurement."
                }
            }
            webApp = container {
                technology "TypeScript, Next.js 15"
                tag "Web Browser"
            }
            mobileApp = container {
                tag "Mobile App"
            }
            springService = container {
                technology "Java 21, Spring Boot 3"
                tags "Microservice,JVM"
            }
            lambda = container {
                technology "AWS Lambda, Node.js 22"
                tags "Serverless,Amazon Web Services - Lambda"
            }
            database = container {
                tag "Database"
            }
            queue = container {
                tag "Queue"
            }
            controller = component {
                technology "Spring MVC REST Controller"
                tag "Controller"
            }
            bookingController = controller {
                description "Validates and orchestrates booking requests."
            }
            repository = component {
                technology "Spring Data JPA"
                tag "Repository"
            }
            adapter = component {
                technology "Spring WebClient"
                tag "Adapter"
            }
            cloudNode = deploymentNode {
                tag "Cloud"
            }
            gateway = infrastructureNode {
                tag "Gateway"
            }
            policy = element {
                metadata "Policy"
                tag "Policy"
            }

            // A group archetype: "domain" starts a group, as "group" does.
            domain = group

            // Relationship archetypes, used as --https-> and --event->.
            https = -> {
                technology "JSON/HTTPS"
            }
            event = -> {
                technology "Amazon EventBridge"
                tags "Asynchronous"
            }
            jdbc = -> {
                technology "JDBC/TLS"
                tag "Data Access"
            }
        }

        # ---------------------------------------------------------------- people

        group "Customers" {
            traveller = person "Traveller" "Searches for, books and manages trips." "Customer" {
                url "https://voyago.example/personas/traveller"
                properties {
                    "segment" "Consumer"
                }
                perspectives {
                    "Privacy" "Holds passport and payment details." "High"
                    perspective "Accessibility" {
                        description "Must be able to book with a screen reader."
                        value "WCAG 2.2 AA"
                        url "https://voyago.example/accessibility"
                    }
                }
            }
            corporate = person "Corporate Travel Manager" "Sets travel policy and approves trips for a company." "Customer,B2B"
        }

        group "${ORG}/Staff" {
            consultant = person "Travel Consultant" "Handles complex itineraries and disruption by phone and chat." "Staff"
            finance = person "Finance Analyst" "Reconciles supplier invoices and payments." "Staff"
        }

        # ------------------------------------------------------- custom elements

        travelPolicy = policy "Corporate Travel Policy" "Rules on cabin class, hotel caps and approval for each company."
        contracts = element "Supplier Contracts" "Agreement" "Negotiated net rates and commission with suppliers." "Contract"
        directive = element "Package Travel Directive" "Regulation" "EU rules on package holidays and customer refunds." "Regulation"

        # ------------------------------------------------------ partner systems

        group "Partners" {
            gds = externalSystem "Global Distribution System" "Flight inventory, fares and ticketing."
            hotels = externalSystem "Hotel Wholesaler" "Hotel inventory at net rates."
            cars = externalSystem "Car Rental Broker" "Car rental availability and bookings."
            rail = externalSystem "Rail & Ferry Aggregator" "Rail and ferry tickets across Europe."
            psp = externalSystem "Payment Service Provider" "Card authorisation, capture and refunds." {
                perspectives {
                    "Security" "PCI DSS Level 1 service provider." "Compliant"
                }
            }
            fraud = externalSystem "Fraud Screening Service" "Scores each payment for fraud risk."
            comms = externalSystem "E-mail & SMS Gateway" "Sends transactional e-mails and texts."
            llm = externalSystem "Hosted LLM Service" "Large language models, hosted in Azure OpenAI." "AI"
            sso = externalSystem "Corporate Identity Provider" "A corporate customer's SAML or OIDC single sign-on."
            expenses = externalSystem "Corporate Expense System" "Receives trip costs for expense reports."
        }

        # ------------------------------------------------------ Voyago systems

        group "${ORG}" {

            group "Digital" {

                voyago = internalSystem "${ORG} Booking Platform" {
                    description """
                        Lets customers search, book, pay for and manage trips, on the
                        web, on phones, and at airport kiosks.
                        """
                    url "${SUPPORT_URL}/platform"

                    // This system's own documentation and decisions.
                    # !docs platform/docs
                    # !decisions platform/adrs madr

                    web = webApp "Web Application" "Lets travellers search, book and manage trips in a browser."
                    mobile = mobileApp "Mobile App" "Search, booking, boarding passes and trip alerts." "React Native"
                    kiosk = container "Airport Kiosk App" "Check-in and disruption rebooking at airport kiosks." "Kotlin, Android" "Kiosk"
                    opsCli = container "Ops CLI" "Lets engineers replay events and fix stuck bookings." "Go, Cobra" "CLI"

                    domain "Booking domain" {
                        booking = springService "Booking Service" "Prices, holds and confirms bookings." {
                            group "API layer" {
                                bookingApi = bookingController "Booking API Controller"
                                tripApi = controller "Trip API Controller" "Reads and changes existing trips."
                            }
                            policyCheck = component "Policy Checker" "Checks a trip against its company's travel policy." "Java"
                            pricing = component "Pricing Engine" "Applies mark-ups, discounts and fees." "Java, Drools" "Rules"
                            group "Supplier adapters" {
                                flights = adapter "Flight Adapter" "Talks to the GDS."
                                hotelAdapter = adapter "Hotel Adapter" "Talks to the hotel wholesaler."
                                carAdapter = adapter "Car Adapter" "Talks to the car rental broker."
                                railAdapter = adapter "Rail Adapter" "Talks to the rail and ferry aggregator."
                            }
                            paymentClient = component "Payment Client" "Calls the Payment Service." "Spring Cloud OpenFeign"
                            repo = repository "Booking Repository" "Stores bookings and their history."
                            publisher = component "Event Publisher" "Publishes booking events." "AWS SDK for Java 2" {
                                // A component's group can be given as a property.
                                group "Messaging"
                            }

                            # The component finder scans compiled code for components.
                            # !components {
                            #     classes target/classes
                            #     strategy {
                            #         technology "Spring MVC REST Controller"
                            #         matcher annotation "org.springframework.web.bind.annotation.RestController"
                            #     }
                            # }
                        }
                        bookingDb = database "Booking Database" "Bookings, passengers and tickets." "Amazon Aurora PostgreSQL 16"
                    }

                    domain "Search domain" {
                        search = container "Search Service" "Fans out availability searches to suppliers." "Go 1.23" "Microservice"
                        searchIndex = database "Search Index" "Destinations, hotels and cached fares." "Amazon OpenSearch Service"
                        cache = container "Availability Cache" "Short-lived supplier availability." "Amazon ElastiCache for Redis" "Cache"
                    }

                    domain "Payments domain" {
                        payments = springService "Payment Service" "Authorises, captures and refunds payments." {
                            url "https://voyago.example/services/payments"
                            perspectives {
                                "Security" "In PCI DSS scope; holds tokens, never card numbers." "High"
                            }
                            paymentApi = controller "Payment API Controller" "Takes payment requests from other services."
                            tokens = component "Card Tokeniser" "Swaps card numbers for PSP tokens." "Java"
                            fraudClient = adapter "Fraud Client" "Asks for a fraud score before authorising."
                            pspClient = adapter "PSP Client" "Authorises, captures and refunds through the PSP."
                            ledger = repository "Ledger Repository" "Double-entry ledger of every money movement."
                        }
                        vault = database "Payments Ledger" "Ledger entries and PSP tokens." "Amazon Aurora PostgreSQL 16"
                        reconciler = container "Reconciliation Job" "Matches PSP settlements with the ledger each night." "Spring Batch" "Batch"
                    }

                    events = queue "Event Bus" "Booking, payment and trip events." "Amazon EventBridge"
                    notifier = lambda "Notification Service" "Sends confirmations, reminders and disruption alerts."
                    itinerary = container "Itinerary Service" "Builds itineraries and boarding passes." "Node.js 22, NestJS" "Microservice"
                    documents = container "Travel Documents Store" "Tickets, invoices and boarding passes as PDFs." "Amazon S3" "Bucket"
                    assistant = container "Trip Assistant" "Chat agent that answers questions and rebooks trips." "Python 3.13, LangGraph" "AI Agent" {
                        // Implicit relationships: the source is the element whose block they're in.
                        -> voyago.searchIndex "Looks up destinations in" "HTTPS"
                        this --https-> llm "Plans answers and actions with"
                    }
                }

                loyalty = internalSystem "${ORG} Rewards" "Earns and redeems loyalty points." {
                    rewardsApi = container "Rewards API" "Points balance, earning and redemption." "Azure Functions, C# 13" "Serverless,Microsoft Azure - Function Apps"
                    rewardsDb = database "Rewards Store" "Members, balances and transactions." "Azure Cosmos DB"
                    rewardsLedger = queue "Points Events" "Points earned and redeemed." "Azure Service Bus"

                    rewardsApi -> rewardsDb "Reads from and writes to" "Cosmos DB SQL API" "Data Access"
                    rewardsApi -> rewardsLedger "Publishes points events to" "AMQP" "Asynchronous"
                }

                carbon = internalSystem "Carbon Offset Service" "Will offset the emissions of each trip." "Future"
            }

            group "Back Office" {
                backoffice = internalSystem "Back Office Console" "Consultant and finance tools: trips, refunds and supplier invoices." "Console"
            }

            group "Data" {
                analytics = internalSystem "Travel Insights Platform" "Reporting, demand forecasting and pricing models." "Google Cloud Platform - BigQuery"
            }
        }

        # ---------------------------------------------------------- relationships

        // People to systems and containers.
        traveller -> voyago.web "Searches for and books trips using" "HTTPS"
        traveller -> voyago.mobile "Books and manages trips using"
        traveller -> voyago.kiosk "Checks in and rebooks using"
        traveller -> voyago.assistant "Asks questions and rebooks through" "HTTPS, WebSocket"
        corporate -> voyago.web "Approves trips and runs reports using"
        corporate -> sso "Signs in through"
        corporate -> travelPolicy "Maintains"
        consultant -> backoffice "Manages trips and refunds using"
        finance -> backoffice "Reconciles invoices using"

        // Named relationships, which views and !relationship can refer to.
        signIn = voyago.web -> sso "Signs corporate users in through" "SAML 2.0"

        // Explicit relationships with both ends named, and a block of their own.
        voyago.web -> voyago.search "Searches availability through" "JSON/HTTPS"
        voyago.mobile -> voyago.search "Searches availability through" "JSON/HTTPS"
        voyago.kiosk -> voyago.booking.tripApi "Rebooks disrupted trips through" "JSON/HTTPS"
        voyago.web -> voyago.booking.bookingApi "Books trips through" "JSON/HTTPS" {
            url "https://voyago.example/api/bookings"
            properties {
                "rate-limit" "100/s per customer"
            }
            perspectives {
                "Availability" "Booking must survive the loss of one availability zone."
            }
        }
        voyago.mobile -> voyago.booking.bookingApi "Books trips through" "JSON/HTTPS"
        voyago.web -> voyago.booking.tripApi "Manages trips through" "JSON/HTTPS"
        voyago.mobile -> voyago.booking.tripApi "Manages trips through" "JSON/HTTPS"
        voyago.opsCli -> voyago.events "Replays events on" "AWS CLI" "Operations"

        // Search.
        voyago.search -> voyago.cache "Reads from and writes to" "RESP/TLS"
        voyago.search -> voyago.searchIndex "Queries" "HTTPS"
        voyago.search --https-> gds "Requests flight availability from" "EDIFACT over HTTPS"
        voyago.search --https-> hotels "Requests hotel availability from"
        voyago.search --https-> cars "Requests car availability from"
        voyago.search --https-> rail "Requests rail availability from"

        // Booking Service components.
        voyago.booking.bookingApi -> voyago.booking.policyCheck "Checks corporate trips with"
        voyago.booking.bookingApi -> voyago.booking.pricing "Prices offers with"
        voyago.booking.bookingApi -> voyago.booking.paymentClient "Takes payment with"
        voyago.booking.bookingApi -> voyago.booking.repo "Saves bookings with"
        voyago.booking.bookingApi -> voyago.booking.publisher "Announces bookings with"
        voyago.booking.tripApi -> voyago.booking.repo "Reads and changes trips with"
        voyago.booking.tripApi -> voyago.booking.publisher "Announces trip changes with"
        voyago.booking.policyCheck -> travelPolicy "Applies"
        voyago.booking.pricing -> voyago.booking.flights "Holds flights through"
        voyago.booking.pricing -> voyago.booking.hotelAdapter "Holds rooms through"
        voyago.booking.pricing -> voyago.booking.carAdapter "Holds cars through"
        voyago.booking.pricing -> voyago.booking.railAdapter "Holds tickets through"
        voyago.booking.flights --https-> gds "Prices, holds and tickets flights with" "EDIFACT over HTTPS"
        voyago.booking.hotelAdapter --https-> hotels "Books rooms with"
        voyago.booking.carAdapter --https-> cars "Books cars with"
        voyago.booking.railAdapter --https-> rail "Books tickets with"
        voyago.booking.paymentClient --https-> voyago.payments.paymentApi "Requests payment from"
        voyago.booking.repo --jdbc-> voyago.bookingDb "Reads from and writes to"
        voyago.booking.publisher --event-> voyago.events "Publishes BookingConfirmed and TripChanged to"

        // Payment Service components.
        voyago.payments.paymentApi -> voyago.payments.tokens "Tokenises cards with"
        voyago.payments.paymentApi -> voyago.payments.fraudClient "Screens payments with"
        voyago.payments.paymentApi -> voyago.payments.pspClient "Authorises and captures with"
        voyago.payments.paymentApi -> voyago.payments.ledger "Records movements with"
        voyago.payments.tokens --https-> psp "Exchanges card numbers for tokens with"
        voyago.payments.fraudClient --https-> fraud "Gets a fraud score from"
        voyago.payments.pspClient --https-> psp "Authorises, captures and refunds through"
        voyago.payments.ledger --jdbc-> voyago.vault "Reads from and writes to"
        voyago.reconciler --jdbc-> voyago.vault "Reads ledger entries from"
        voyago.reconciler -> psp "Downloads settlement files from" "SFTP"

        // Events and the services that react to them.
        voyago.events --event-> voyago.notifier "Triggers"
        voyago.events --event-> voyago.itinerary "Delivers trip events to"
        voyago.notifier --https-> comms "Sends e-mails and texts through"
        voyago.itinerary -> voyago.documents "Stores tickets and boarding passes in" "AWS SDK"
        voyago.web -> voyago.documents "Downloads documents from" "Pre-signed HTTPS URLs"
        voyago.assistant -> voyago.booking.tripApi "Rebooks trips through" "JSON/HTTPS"

        // Other systems.
        voyago.events -> loyalty.rewardsApi "Delivers BookingConfirmed to" "Azure Event Grid" "Asynchronous,Cross-cloud"
        voyago.web -> loyalty.rewardsApi "Shows points balances from" "JSON/HTTPS" "Cross-cloud"
        voyago.events -> analytics "Streams events to" "Pub/Sub" "Asynchronous,Cross-cloud,Telemetry"
        voyago.bookingDb -> analytics "Replicates bookings to" "Datastream (CDC)" "Telemetry,Cross-cloud"
        backoffice -> voyago.booking.tripApi "Changes and refunds trips through" "JSON/HTTPS"
        backoffice -> voyago.payments.paymentApi "Issues refunds through" "JSON/HTTPS"
        backoffice -> expenses "Sends trip costs to" "CSV over SFTP"
        voyago -> carbon "Will request offsets from" "JSON/HTTPS" "Future"
        contracts -> gds "Sets the fares loaded into"
        contracts -> hotels "Sets the rates loaded into"
        directive -> voyago "Regulates refunds offered by"
        directive -> travelPolicy "Sets the refund rules in"
        travelPolicy -> contracts "Limits which fares to use from"

        // A long line split across lines with a backslash.
        analytics -> voyago.booking.pricing \
            "Publishes demand forecasts used by" \
            "BigQuery export to S3"

        # ----------------------------------------------------------- finders

        // Change an element defined earlier.
        !element gds {
            properties {
                "contract" "MSA-2024-17"
            }
        }

        // Change every element an expression matches.
        !elements "element.tag==Database" {
            tag "Backed Up"
            perspectives {
                "Backup" "Point-in-time recovery for 35 days."
            }
        }

        // Change a relationship defined earlier, by its identifier.
        !relationship signIn {
            tag "Identity"
            url "https://voyago.example/sso"
        }

        // Change every relationship an expression matches.
        !relationships "*->voyago.payments.paymentApi" {
            tag "Sensitive"
        }

        // Code instead of DSL, for what the DSL can't say.
        # !script groovy {
        #     workspace.model.softwareSystems.each { it.addProperty("generated", "true") }
        # }
        # !plugin com.example.structurizr.TagSuppliersPlugin {
        #     "tag" "Supplier"
        # }

        // The rest of the model could live in its own file.
        # !include deployment/live.dsl

        # ---------------------------------------------------------- deployment

        development = deploymentEnvironment "Development" {
            deploymentNode "Developer Laptop" "An engineer's machine." "macOS or Windows 11" {
                deploymentNode "Web Browser" "" "Chrome, Firefox or Safari" {
                    instanceOf voyago.web
                }
                deploymentNode "Docker Desktop" "" "Docker Engine 27" {
                    deploymentNode "booking" "" "Docker container" {
                        instanceOf voyago.booking
                    }
                    deploymentNode "payments" "" "Docker container" {
                        instanceOf voyago.payments
                    }
                    deploymentNode "search" "" "Docker container" {
                        instanceOf voyago.search
                    }
                    deploymentNode "postgres" "" "PostgreSQL 16 container" {
                        instanceOf voyago.bookingDb
                        instanceOf voyago.vault
                    }
                    deploymentNode "localstack" "Emulates AWS services." "LocalStack 4" {
                        instanceOf voyago.events
                        instanceOf voyago.notifier
                        instanceOf voyago.documents
                    }
                }
            }
        }

        live = deploymentEnvironment "Live" {
            // Instances only talk to instances in their own deployment group.
            primary = deploymentGroup "Primary"
            standby = deploymentGroup "Standby"

            aws = cloudNode "Amazon Web Services" "Hosts the booking platform." "" "Amazon Web Services - AWS Cloud" {
                url "https://aws.amazon.com"
                properties {
                    "account" "voyago-prod"
                }
                perspectives {
                    "Cost" "About 60% of the cloud bill."
                }

                dns = infrastructureNode "Route 53" "Latency-based DNS with health checks." "Amazon Route 53" "Amazon Web Services - Route 53"
                cdn = infrastructureNode "CloudFront" "Caches static assets and terminates TLS." "Amazon CloudFront" "Amazon Web Services - CloudFront"
                identity = infrastructureNode "Cognito" "Customer accounts and tokens." "Amazon Cognito" "Amazon Web Services - Cognito"

                euw1 = deploymentNode "${PRIMARY_REGION}" "Primary region." "" "Amazon Web Services - Region" {
                    deploymentGroup primary

                    alb = gateway "Application Load Balancer" "Routes API traffic to the cluster." "AWS ALB" {
                        tag "Amazon Web Services - Elastic Load Balancing"
                    }
                    apigw = gateway "API Gateway" "Partner and mobile API, with usage plans." "Amazon API Gateway" {
                        tag "Amazon Web Services - API Gateway"
                    }

                    eks = deploymentNode "EKS Cluster" "Runs the services." "Amazon EKS 1.31" "Amazon Web Services - Elastic Kubernetes Service" {
                        deploymentNode "booking" "" "Kubernetes Deployment" "Kubernetes - deploy" "3..12" {
                            containerInstance voyago.booking {
                                healthCheck "Readiness" "https://booking.internal/actuator/health/readiness" 30 500
                            }
                        }
                        deploymentNode "payments" "" "Kubernetes Deployment" "Kubernetes - deploy" "3..6" {
                            containerInstance voyago.payments
                        }
                        deploymentNode "search" "" "Kubernetes Deployment" "Kubernetes - deploy" "4..20" {
                            containerInstance voyago.search
                        }
                        deploymentNode "itinerary" "" "Kubernetes Deployment" "Kubernetes - deploy" "2" {
                            containerInstance voyago.itinerary
                        }
                        deploymentNode "assistant" "" "Kubernetes Deployment" "Kubernetes - deploy" "2..8" {
                            containerInstance voyago.assistant
                        }
                        deploymentNode "reconciler" "" "Kubernetes CronJob" "Kubernetes - pod" {
                            containerInstance voyago.reconciler
                        }
                    }

                    deploymentNode "Aurora" "" "Amazon Aurora PostgreSQL" "Amazon Web Services - Aurora" {
                        deploymentNode "booking-cluster" "Writer and two readers." "db.r7g.2xlarge" "" "3" {
                            containerInstance voyago.bookingDb
                        }
                        deploymentNode "payments-cluster" "Writer and one reader." "db.r7g.xlarge" "" "2" {
                            containerInstance voyago.vault
                        }
                    }
                    deploymentNode "OpenSearch" "" "Amazon OpenSearch Service" "Amazon Web Services - OpenSearch Service" "3" {
                        containerInstance voyago.searchIndex
                    }
                    deploymentNode "ElastiCache" "" "Redis 7, cluster mode" "Amazon Web Services - ElastiCache" "3" {
                        containerInstance voyago.cache
                    }
                    deploymentNode "EventBridge" "" "Amazon EventBridge" "Amazon Web Services - EventBridge" {
                        containerInstance voyago.events
                    }
                    deploymentNode "Lambda" "" "AWS Lambda" "Amazon Web Services - Lambda" {
                        containerInstance voyago.notifier
                    }
                    deploymentNode "S3" "" "Amazon S3, cross-region replication" "Amazon Web Services - Simple Storage Service" {
                        containerInstance voyago.documents
                    }
                }

                // The standby region runs a smaller copy of the services that take bookings.
                use1 = deploymentNode "${DR_REGION}" "Warm standby region." "" "Amazon Web Services - Region" {
                    deploymentGroup standby

                    albStandby = gateway "Application Load Balancer" "Takes traffic when the primary region fails." "AWS ALB"
                    deploymentNode "EKS Cluster" "" "Amazon EKS 1.31" "Amazon Web Services - Elastic Kubernetes Service" {
                        deploymentNode "booking" "" "Kubernetes Deployment" "Kubernetes - deploy" "1..12" {
                            containerInstance voyago.booking
                        }
                        deploymentNode "payments" "" "Kubernetes Deployment" "Kubernetes - deploy" "1..6" {
                            containerInstance voyago.payments
                        }
                    }
                    deploymentNode "Aurora Global Database" "Read replica, promoted on failover." "Amazon Aurora PostgreSQL" "Amazon Web Services - Aurora" {
                        containerInstance voyago.bookingDb
                        containerInstance voyago.vault
                    }
                }
            }

            azure = cloudNode "Microsoft Azure" "Hosts the loyalty programme and the LLM." "" "Microsoft Azure - Subscriptions" {
                // Shared by both AWS regions, so in both groups.
                deploymentGroup "primary,standby"
                rg = deploymentNode "rg-rewards-prod" "West Europe" "Azure resource group" "Microsoft Azure - Resource Groups" {
                    apim = gateway "API Management" "Fronts the Rewards API." "Azure API Management" {
                        tag "Microsoft Azure - API Management Services"
                    }
                    deploymentNode "Function App" "" "Azure Functions, Premium plan" "Microsoft Azure - Function Apps" {
                        containerInstance loyalty.rewardsApi
                    }
                    deploymentNode "Cosmos DB" "" "Azure Cosmos DB for NoSQL" "Microsoft Azure - Azure Cosmos DB" {
                        containerInstance loyalty.rewardsDb
                    }
                    deploymentNode "Service Bus" "" "Azure Service Bus, Standard" "Microsoft Azure - Azure Service Bus" {
                        containerInstance loyalty.rewardsLedger
                    }
                    deploymentNode "Azure OpenAI" "" "Azure OpenAI Service" "Microsoft Azure - Azure OpenAI" {
                        softwareSystemInstance llm
                    }
                }
            }

            gcp = cloudNode "Google Cloud" "Hosts analytics." "" "Google Cloud Platform - DataAnalytics" {
                deploymentGroup "primary,standby"
                euw4 = deploymentNode "europe-west4" "" "Google Cloud region" "Google Cloud Platform - Compute" {
                    pubsub = infrastructureNode "Pub/Sub" "Receives the event stream from AWS." "Google Cloud Pub/Sub" "Google Cloud Platform - IntegrationServices"
                    deploymentNode "BigQuery" "" "BigQuery" "Google Cloud Platform - BigQuery" {
                        softwareSystemInstance analytics
                    }
                }
            }

            deploymentNode "Traveller's Phone" "" "iOS or Android" {
                instanceOf voyago.mobile "primary,standby"
            }
            deploymentNode "Traveller's Computer" "" "Windows, macOS or Linux" {
                deploymentNode "Web Browser" "" "Chrome, Edge, Firefox or Safari" {
                    // Clients reach whichever region is serving.
                    instanceOf voyago.web "primary,standby"
                }
            }
            deploymentNode "Airport Kiosk" "" "Android tablet" "" "40..60" {
                instanceOf voyago.kiosk "primary,standby"
            }

            // How traffic really flows in Live: through DNS, the CDN and load balancers,
            // not straight from apps to services as the static model says.
            aws.dns -> aws.cdn "Resolves to"
            voyago.web -/> voyago.booking {
                voyago.web -> aws.cdn "Sends API calls through" "HTTPS"
                aws.cdn -> aws.euw1.alb "Forwards API calls to" "HTTPS"
                aws.euw1.alb -> voyago.booking "Forwards API calls to" "HTTP/2"
            }
            voyago.mobile -/> voyago.booking {
                voyago.mobile -> aws.euw1.apigw "Sends API calls through" "HTTPS"
                aws.euw1.apigw -> voyago.booking "Forwards API calls to" "HTTP/2"
            }
            voyago.web -> aws.identity "Signs travellers in with" "OIDC"
            aws.use1.albStandby -> voyago.booking "Forwards API calls to, after failover" "HTTP/2"
            voyago.events -> gcp.euw4.pubsub "Streams events to" "Pub/Sub"
            gcp.euw4.pubsub -> analytics "Loads events into"
            azure.rg.apim -> loyalty.rewardsApi "Forwards requests to" "HTTPS"

            // Technology that differs in this environment from the static model.
            !relationships "voyago.booking->voyago.bookingDb" {
                technology "JDBC/TLS, IAM authentication"
            }
        }

        staging = deploymentEnvironment "Staging" {
            deploymentNode "Amazon Web Services" "" "" "Amazon Web Services - AWS Cloud" {
                deploymentNode "${PRIMARY_REGION}" "" "" "Amazon Web Services - Region" {
                    deploymentNode "EKS Cluster" "" "Amazon EKS 1.31" "Amazon Web Services - Elastic Kubernetes Service" {
                        // A software system instance stands for every container of the system.
                        softwareSystemInstance voyago
                    }
                }
            }
        }
    }

    views {

        properties {
            // Renderer settings.
            "structurizr.sort" "type"
            "structurizr.tooltips" "true"
            "structurizr.groups" "true"
            "structurizr.locale" "en-GB"
            "structurizr.timezone" "Europe/Amsterdam"
            // Servers that render the image views' sources.
            "plantuml.url" "https://plantuml.com/plantuml"
            "mermaid.url" "https://mermaid.ink"
            "kroki.url" "https://kroki.io"
        }

        # ------------------------------------------------------- static views

        // No automatic layout, so filtered views can be made from it.
        systemLandscape "Landscape" "Everything Voyago runs and everyone it works with." {
            title "${ORG}: the system landscape"
            include *
            exclude "relationship.tag==Telemetry"
            properties {
                "structurizr.enterpriseBoundary" "true"
            }
        }

        systemContext voyago "Context" "The booking platform and the people and systems around it." {
            include *
            include travelPolicy contracts directive
            exclude carbon
            animation {
                voyago
                traveller corporate
                gds hotels cars rail
                psp fraud comms
                loyalty analytics backoffice
            }
            autolayout tb 300 150
            default
        }

        systemContext loyalty "RewardsContext" {
            include *
            autolayout lr
        }

        container voyago "Containers" "The booking platform's apps, services and data stores." {
            include *
            exclude "relationship.tag==Operations" voyago.opsCli
            animation {
                voyago.web voyago.mobile voyago.kiosk
                voyago.search voyago.searchIndex voyago.cache
                voyago.booking voyago.bookingDb
                voyago.payments voyago.vault voyago.reconciler
                voyago.events voyago.notifier voyago.itinerary voyago.documents
                voyago.assistant
            }
            autolayout tb 200 100 50 true
            properties {
                "structurizr.softwareSystemBoundaries" "true"
            }
        }

        // Only what the Booking Service talks to, both ways.
        container voyago "BookingNeighbourhood" "The Booking Service and its neighbours." {
            include "->voyago.booking->"
            autolayout lr
        }

        container loyalty "RewardsContainers" {
            include *
            // One animation step per line, as an alternative to an animation block.
            animationStep loyalty.rewardsApi
            animationStep loyalty.rewardsDb loyalty.rewardsLedger
            autolayout lr 150 80
        }

        component voyago.booking "BookingComponents" "Inside the Booking Service." {
            include *
            include "element.tag==Policy"
            animation {
                voyago.booking.bookingApi voyago.booking.tripApi
                voyago.booking.policyCheck voyago.booking.pricing
                "element.parent==voyago.booking && element.tag==Adapter"
                voyago.booking.paymentClient voyago.booking.repo voyago.booking.publisher
            }
            autolayout tb
        }

        // "*?" adds what's in scope and the elements it talks to, but not their other relationships.
        component voyago.payments "PaymentComponents" "Inside the Payment Service." {
            include *?
            autoLayout lr
        }

        component voyago.booking "SupplierAdapters" "Only the supplier adapters, and the partners they call." {
            include "element.group==Supplier adapters" gds hotels cars rail
            autolayout lr
        }

        # ------------------------------------------------------ dynamic views

        // Container level, with explicit step numbers and a response (step 11 runs against
        // the web -> booking relationship, so it's drawn as a reply).
        dynamic voyago "BookTrip" "How a traveller searches for and books a trip." {
            title "Book a trip"
            1: traveller -> voyago.web "Searches for a trip"
            2: voyago.web -> voyago.search "Requests availability"
            3: voyago.search -> gds "Gets flight fares"
            4: traveller -> voyago.web "Chooses an offer and pays"
            5: voyago.web -> voyago.booking "Books the offer"
            6: voyago.booking -> voyago.payments "Authorises the payment"
            7: voyago.payments -> psp "Captures the payment"
            8: voyago.booking -> voyago.events "Publishes BookingConfirmed"
            9: voyago.events -> voyago.notifier "Triggers the confirmation"
            10: voyago.notifier -> comms "Sends the confirmation e-mail"
            11: voyago.booking -> voyago.web "Returns the booking reference"
            autolayout lr
        }

        // Parallel steps: each { } block starts from the same step.
        dynamic voyago "AvailabilitySearch" "Search fans out to every supplier at once." {
            voyago.web -> voyago.search "Searches for a trip"
            {
                voyago.search -> gds "Flights"
            }
            {
                voyago.search -> hotels "Hotels"
            }
            {
                voyago.search -> cars "Cars"
            }
            {
                voyago.search -> rail "Trains and ferries"
            }
            // The grammar lets a step take a { url ... properties { ... } } block, but in
            // 6.2.4 the parser keeps the "{" as a token: with a step number or a description
            // it fails, and without either the step's description becomes "{". So no block here.
            voyago.search -> voyago.cache "Caches the results"
            voyago.search -> voyago.web "Returns combined offers"
            autolayout lr
        }

        // Component level.
        dynamic voyago.booking "HoldAndPay" "How the Booking Service holds a flight and takes payment." {
            voyago.web -> voyago.booking.bookingApi "POST /bookings"
            voyago.booking.bookingApi -> voyago.booking.policyCheck "Checks the company's policy"
            voyago.booking.bookingApi -> voyago.booking.pricing "Prices the offer"
            voyago.booking.pricing -> voyago.booking.flights "Holds the seats"
            voyago.booking.flights -> gds "Creates a booking record"
            voyago.booking.bookingApi -> voyago.booking.paymentClient "Takes payment"
            voyago.booking.paymentClient -> voyago.payments "Authorises the card"
            voyago.booking.bookingApi -> voyago.booking.repo "Saves the booking"
            voyago.booking.repo -> voyago.bookingDb "INSERT INTO bookings"
            voyago.booking.bookingApi -> voyago.booking.publisher "Announces it"
            voyago.booking.publisher -> voyago.events "BookingConfirmed"
            autolayout tb
        }

        // Landscape level, with people, systems and a custom element.
        dynamic * "Refund" "A consultant refunds a cancelled trip." {
            consultant -> backoffice "Starts the refund"
            backoffice -> voyago "Cancels the trip and refunds it"
            voyago -> psp "Refunds the card"
            directive -> voyago "Sets the refund deadline"
            autolayout lr
        }

        # --------------------------------------------------- deployment views

        deployment voyago development "DevelopmentDeployment" "A developer's laptop." {
            include *
            autolayout lr
        }

        deployment voyago live "LiveDeployment" "The booking platform in Live, across two AWS regions." {
            include *
            animation {
                live.aws.dns live.aws.cdn
                voyago.web voyago.mobile voyago.kiosk
                live.aws.euw1.alb live.aws.euw1.apigw
                voyago.booking voyago.payments voyago.search
                voyago.bookingDb voyago.vault
            }
            autolayout tb
        }

        // Every system in Live, across all three clouds.
        deployment * "Live" "LiveMultiCloud" "Every system in Live, across all three clouds." {
            include *
            exclude "element.tag==Kubernetes - pod"
            autolayout lr
        }

        deployment * staging "StagingDeployment" {
            include *
            autolayout
        }

        # ----------------------------------------------------- filtered views

        filtered "Landscape" exclude "Future" "LandscapeToday" "The landscape as it is now."
        filtered "Landscape" include "Element,Future,Relationship" "LandscapePlanned" {
            title "The landscape with planned systems"
            description "Includes systems that don't exist yet."
        }

        # ------------------------------------------------------- custom views

        custom "Compliance" "Policy, contracts and regulation" "What constrains what Voyago sells." {
            include travelPolicy contracts directive
            animation {
                directive
                travelPolicy contracts
            }
            autolayout lr
        }

        # -------------------------------------------------------- image views

        // An image rendered by PlantUML from source in a text block.
        image analytics "AnalyticsPipeline" {
            title "Analytics pipeline"
            plantuml """
                @startuml
                left to right direction
                rectangle "EventBridge" as eb
                rectangle "Pub/Sub" as ps
                rectangle "Dataflow" as df
                database "BigQuery" as bq
                eb --> ps
                ps --> df
                df --> bq
                @enduml
                """
        }

        // Mermaid source, and different images for light and dark mode.
        image voyago.events "EventFlow" {
            light {
                mermaid """
                    flowchart LR
                        Booking --> EventBridge --> Notifications
                    """
            }
            dark {
                mermaid """
                    %%{init: {'theme': 'dark'}}%%
                    flowchart LR
                        Booking --> EventBridge --> Notifications
                    """
            }
        }

        // Any diagram type Kroki renders, here Graphviz.
        image * "SupplierMap" {
            kroki graphviz """
                digraph suppliers {
                    rankdir=LR
                    Search -> GDS
                    Search -> Hotels
                    Search -> Cars
                    Search -> Rail
                }
                """
        }

        # ------------------------------------------------------------- styles

        styles {
            element "Element" {
                shape Box
                background #ffffff
                color #1e1e1e
                stroke #444444
                strokeWidth 2
                fontSize 22
                border solid
                opacity 100
                metadata true
                description true
                width 450
                height 300
            }
            element "Person" {
                shape Person
                background #08427b
                color #ffffff
            }
            element "Staff" {
                background #5a6f80
            }
            element "Software System" {
                shape RoundedBox
                background #1168bd
                color #ffffff
            }
            element "External" {
                background #8a8a8a
                stroke #5c5c5c
            }
            element "Future" {
                border dashed
                opacity 60
            }
            element "Console" {
                shape Window
            }
            element "Container" {
                background #438dd5
                color #ffffff
            }
            element "Web Browser" {
                shape WebBrowser
            }
            element "Mobile App" {
                shape MobileDevicePortrait
                width 300
                height 450
            }
            element "Kiosk" {
                shape MobileDeviceLandscape
            }
            element "CLI" {
                shape Shell
            }
            element "Batch" {
                shape Terminal
            }
            element "Microservice" {
                shape Hexagon
            }
            element "Database" {
                shape Cylinder
            }
            element "Cache" {
                shape Cylinder
                background #6fa8dc
            }
            element "Queue" {
                shape Pipe
                width 500
                height 200
            }
            element "Bucket" {
                shape Bucket
            }
            element "AI Agent" {
                shape Robot
                icon https://static.structurizr.com/icons/robot.png
                iconPosition Top
            }
            element "Component" {
                shape Component
                background #85bbf0
                color #000000
            }
            element "Rules" {
                shape Diamond
            }
            element "Policy" {
                shape Ellipse
                background #ffe6cc
                colour #7a4100
            }
            element "Contract" {
                shape Folder
                background #ffe6cc
                color #7a4100
            }
            element "Regulation" {
                shape Circle
                background #ffe6cc
                color #7a4100
                fontSize 18
            }
            element "Deployment Node" {
                background #ffffff
                color #333333
                stroke #888888
                border dotted
            }
            element "Infrastructure Node" {
                shape RoundedBox
                iconPosition Left
            }
            element "Gateway" {
                shape RoundedBox
                background #f5f5f5
                color #333333
            }
            element "Group:${ORG}/Digital" {
                color #1168bd
            }
            element "Boundary" {
                strokeWidth 3
            }

            relationship "Relationship" {
                thickness 2
                color #707070
                style solid
                routing Direct
                fontSize 22
                width 300
                position 50
                opacity 100
                jump false
                metadata true
                description true
            }
            relationship "Asynchronous" {
                dashed true
                style dashed
            }
            relationship "Telemetry" {
                style dotted
                opacity 40
                routing Curved
            }
            relationship "Sensitive" {
                color #b30000
                thickness 3
            }
            relationship "Cross-cloud" {
                routing Orthogonal
                jump true
                position 30
            }
            relationship "Future" {
                style dashed
                color #999999
            }

            // Overrides for light and dark mode.
            light {
                element "Element" {
                    background #ffffff
                }
                relationship "Relationship" {
                    color #555555
                }
            }
            dark {
                element "Element" {
                    background #1e1e1e
                    color #e0e0e0
                    stroke #aaaaaa
                }
                relationship "Relationship" {
                    color #bbbbbb
                }
            }
        }

        // Installed themes give the cloud tags their icons and colours.
        themes amazon-web-services-2025.07 microsoft-azure-2025.11 google-cloud-platform-2025.09
        theme kubernetes

        terminology {
            person "Person"
            softwareSystem "System"
            container "Container"
            component "Component"
            deploymentNode "Node"
            infrastructureNode "Infrastructure"
            relationship "Relationship"
            metadata square
        }
    }

    configuration {
        // More than one system has containers, so the workspace can't be system-scoped.
        scope none
        visibility private
        users {
            architect@voyago.example write
            reviewer@voyago.example read
        }
    }
}
